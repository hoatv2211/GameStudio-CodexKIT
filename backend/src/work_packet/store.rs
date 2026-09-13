use super::{reduce_packet, PacketEvent, WorkPacket};
use crate::state::AppError;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct PacketStore {
    root: PathBuf,
    writer: Arc<Mutex<()>>,
}

impl PacketStore {
    pub fn new(root: impl AsRef<Path>) -> Result<Self, AppError> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root)
            .map_err(|_| AppError::new("packet_store", "Cannot create packet store."))?;
        Ok(Self {
            root,
            writer: Arc::new(Mutex::new(())),
        })
    }

    pub fn create(&self, packet: WorkPacket) -> Result<(), AppError> {
        let _writer = self
            .writer
            .lock()
            .map_err(|_| AppError::new("packet_store", "Packet store lock is unavailable."))?;
        let dir = self.packet_dir(&packet.project_id, &packet.id)?;
        fs::create_dir_all(&dir)
            .map_err(|_| AppError::new("packet_store", "Cannot create packet directory."))?;
        let snapshot = dir.join("snapshot.json");
        if snapshot.exists() {
            return Err(AppError::new(
                "packet_exists",
                "Work packet already exists.",
            ));
        }
        let bytes = serde_json::to_vec_pretty(&packet)
            .map_err(|_| AppError::new("packet_store", "Cannot encode work packet."))?;
        fs::write(&snapshot, bytes)
            .map_err(|_| AppError::new("packet_store", "Cannot persist work packet."))?;
        fs::write(dir.join("events.jsonl"), b"")
            .map_err(|_| AppError::new("packet_store", "Cannot initialize packet journal."))
    }

    pub fn load(&self, project_id: &str, packet_id: &str) -> Result<WorkPacket, AppError> {
        let dir = self.packet_dir(project_id, packet_id)?;
        let snapshot: WorkPacket =
            serde_json::from_slice(&fs::read(dir.join("snapshot.json")).map_err(|_| {
                AppError::new("packet_missing", "Work packet snapshot is unavailable.")
            })?)
            .map_err(|_| AppError::new("packet_corrupt", "Work packet snapshot is corrupt."))?;
        let file = fs::File::open(dir.join("events.jsonl"))
            .map_err(|_| AppError::new("packet_corrupt", "Work packet journal is unavailable."))?;
        let mut current = snapshot;
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|_| {
                AppError::new("packet_corrupt", "Work packet journal cannot be read.")
            })?;
            if line.trim().is_empty() {
                continue;
            }
            let event: PacketEvent = serde_json::from_str(&line).map_err(|_| {
                AppError::new(
                    "packet_corrupt",
                    "Work packet journal contains invalid JSON.",
                )
            })?;
            current = reduce_packet(&current, event)?;
        }
        Ok(current)
    }

    pub fn list(&self, project_id: &str) -> Result<Vec<WorkPacket>, AppError> {
        if !safe_id(project_id) {
            return Err(AppError::new(
                "packet_identity",
                "Packet project identity is invalid.",
            ));
        }
        let project_root = self.root.join("packets").join(project_id);
        if !project_root.exists() {
            return Ok(Vec::new());
        }
        let entries = fs::read_dir(&project_root)
            .map_err(|_| AppError::new("packet_store", "Cannot list work packets."))?;
        let mut packets = Vec::new();
        for entry in entries {
            let entry =
                entry.map_err(|_| AppError::new("packet_store", "Cannot list work packets."))?;
            let file_type = entry
                .file_type()
                .map_err(|_| AppError::new("packet_store", "Cannot inspect work packet."))?;
            if !file_type.is_dir() {
                return Err(AppError::new(
                    "packet_corrupt",
                    "Packet store contains an unexpected entry.",
                ));
            }
            let packet_id = entry.file_name().to_string_lossy().into_owned();
            if !safe_id(&packet_id) {
                return Err(AppError::new(
                    "packet_corrupt",
                    "Packet store contains an invalid identity.",
                ));
            }
            packets.push(self.load(project_id, &packet_id)?);
        }
        packets.sort_by(|left, right| {
            right
                .revision
                .cmp(&left.revision)
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(packets)
    }

    pub fn append(
        &self,
        expected_revision: u64,
        event: PacketEvent,
    ) -> Result<WorkPacket, AppError> {
        let _writer = self
            .writer
            .lock()
            .map_err(|_| AppError::new("packet_store", "Packet store lock is unavailable."))?;
        let current = self.load_for_event(&event)?;
        if current.revision != expected_revision {
            return Err(AppError::new(
                "packet_revision",
                "Work packet revision is stale.",
            ));
        }
        let dir = self.packet_dir(&current.project_id, &current.id)?;
        if !event.event_id.is_empty() {
            for persisted in read_events(&dir.join("events.jsonl"))? {
                if persisted.event_id == event.event_id {
                    return if persisted == event {
                        Ok(current)
                    } else {
                        Err(AppError::new(
                            "packet_event_conflict",
                            "Work packet event identity was reused.",
                        ))
                    };
                }
            }
        }
        let next = reduce_packet(&current, event.clone())?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("events.jsonl"))
            .map_err(|_| AppError::new("packet_store", "Cannot append work packet journal."))?;
        let line = serde_json::to_string(&event)
            .map_err(|_| AppError::new("packet_store", "Cannot encode packet event."))?;
        writeln!(file, "{line}")
            .map_err(|_| AppError::new("packet_store", "Cannot flush packet event."))?;
        file.flush()
            .map_err(|_| AppError::new("packet_store", "Cannot flush packet event."))?;
        file.sync_data()
            .map_err(|_| AppError::new("packet_store", "Cannot commit packet event."))?;
        Ok(next)
    }

    fn load_for_event(&self, event: &PacketEvent) -> Result<WorkPacket, AppError> {
        let mut candidates = Vec::new();
        if self.root.join("packets").exists() {
            collect_snapshots(&self.root.join("packets"), &mut candidates)?;
        }
        for snapshot in candidates {
            let bytes = fs::read(&snapshot).map_err(|_| {
                AppError::new("packet_corrupt", "Work packet snapshot cannot be read.")
            })?;
            let packet: WorkPacket = serde_json::from_slice(&bytes)
                .map_err(|_| AppError::new("packet_corrupt", "Work packet snapshot is corrupt."))?;
            if packet.id == event.packet_id {
                return self.load(&packet.project_id, &packet.id);
            }
        }
        Err(AppError::new(
            "packet_missing",
            "Work packet snapshot is unavailable.",
        ))
    }

    fn packet_dir(&self, project_id: &str, packet_id: &str) -> Result<PathBuf, AppError> {
        if !safe_id(project_id) || !safe_id(packet_id) {
            return Err(AppError::new(
                "packet_identity",
                "Packet identity is invalid.",
            ));
        }
        Ok(self.root.join("packets").join(project_id).join(packet_id))
    }
}

fn safe_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn collect_snapshots(root: &Path, out: &mut Vec<PathBuf>) -> Result<(), AppError> {
    let entries = fs::read_dir(root)
        .map_err(|_| AppError::new("packet_corrupt", "Packet store cannot be inspected."))?;
    for entry in entries {
        let entry = entry
            .map_err(|_| AppError::new("packet_corrupt", "Packet store cannot be inspected."))?;
        let path = entry.path();
        if path.is_dir() {
            collect_snapshots(&path, out)?;
        } else if path.file_name().is_some_and(|name| name == "snapshot.json") {
            out.push(path);
        }
    }
    Ok(())
}

fn read_events(path: &Path) -> Result<Vec<PacketEvent>, AppError> {
    let file = fs::File::open(path)
        .map_err(|_| AppError::new("packet_corrupt", "Work packet journal is unavailable."))?;
    let mut events = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line
            .map_err(|_| AppError::new("packet_corrupt", "Work packet journal cannot be read."))?;
        if line.trim().is_empty() {
            continue;
        }
        events.push(serde_json::from_str(&line).map_err(|_| {
            AppError::new(
                "packet_corrupt",
                "Work packet journal contains invalid JSON.",
            )
        })?);
    }
    Ok(events)
}
