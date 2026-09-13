use super::model::{packet_error, PacketEvent, PacketEventKind, PacketStatus, WorkPacket};

pub fn reduce_packet(
    packet: &WorkPacket,
    event: PacketEvent,
) -> Result<WorkPacket, crate::state::AppError> {
    if event.packet_id != packet.id {
        return Err(packet_error(
            "packet_identity",
            "Packet event identity does not match.",
        ));
    }
    if event.sequence != packet.last_sequence + 1 {
        return Err(packet_error(
            "packet_sequence",
            "Packet event sequence is not monotonic.",
        ));
    }
    if matches!(
        packet.status,
        PacketStatus::Cancelled | PacketStatus::Verified
    ) {
        return Err(packet_error(
            "packet_terminal",
            "Packet no longer accepts runtime events.",
        ));
    }

    let mut next = packet.clone();
    next.last_sequence = event.sequence;
    match event.kind {
        PacketEventKind::AttemptStarted { attempt_id } => {
            if matches!(
                packet.status,
                PacketStatus::Running | PacketStatus::WaitingApproval | PacketStatus::WaitingInput
            ) {
                return Err(packet_error(
                    "packet_active",
                    "Packet already has an active attempt.",
                ));
            }
            next.attempt_id = Some(attempt_id);
            next.attempts = next.attempts.saturating_add(1);
            next.scope_violations.clear();
            next.status = PacketStatus::Running;
            next.reason_code = "attempt_running".into();
        }
        PacketEventKind::WaitingInput => {
            if packet.status != PacketStatus::Running {
                return Err(packet_error("packet_state", "Packet is not running."));
            }
            next.status = PacketStatus::WaitingInput;
            next.reason_code = "waiting_input".into();
        }
        PacketEventKind::WaitingApproval => {
            if packet.status != PacketStatus::Running {
                return Err(packet_error("packet_state", "Packet is not running."));
            }
            next.status = PacketStatus::WaitingApproval;
            next.reason_code = "waiting_approval".into();
        }
        PacketEventKind::Resumed => {
            if !matches!(
                packet.status,
                PacketStatus::WaitingApproval | PacketStatus::WaitingInput
            ) {
                return Err(packet_error("packet_state", "Packet is not waiting."));
            }
            next.status = PacketStatus::Running;
            next.reason_code = "attempt_running".into();
        }
        PacketEventKind::ApprovalDenied => {
            if packet.status != PacketStatus::WaitingApproval {
                return Err(packet_error(
                    "packet_state",
                    "Packet is not waiting for approval.",
                ));
            }
            next.status = PacketStatus::Failed;
            next.reason_code = "approval_denied".into();
        }
        PacketEventKind::AttemptEnded {
            success,
            input_digest,
        } => {
            if matches!(packet.status, PacketStatus::Failed | PacketStatus::Blocked) {
                return Err(packet_error(
                    "packet_terminal_attempt",
                    "The failed attempt no longer accepts a terminal override.",
                ));
            }
            if packet.attempt_id.is_none() {
                return Err(packet_error(
                    "packet_attempt",
                    "Packet has no active attempt.",
                ));
            }
            next.status = if success {
                let active_attempt = packet.attempt_id.as_deref().unwrap_or_default();
                let fresh_success = !packet.check_ids.is_empty()
                    && input_digest.is_some()
                    && packet.check_ids.iter().all(|required| {
                        packet.evidence.iter().any(|item| {
                            item.check_id == *required
                                && item.attempt_id == active_attempt
                                && item.exit_code == 0
                                && Some(item.input_digest.as_str()) == input_digest.as_deref()
                        })
                    });
                if fresh_success {
                    next.reason_code = "checks_verified".into();
                    PacketStatus::Verified
                } else {
                    next.reason_code = if packet.evidence.is_empty() {
                        "checks_missing".into()
                    } else {
                        "checks_stale".into()
                    };
                    PacketStatus::Completed
                }
            } else {
                next.reason_code = "runtime_failed".into();
                PacketStatus::Failed
            };
        }
        PacketEventKind::CheckObserved(evidence) => {
            if packet.attempt_id.as_deref() != Some(evidence.attempt_id.as_str())
                || evidence.packet_id != packet.id
                || !packet.check_ids.iter().any(|id| id == &evidence.check_id)
            {
                return Err(packet_error(
                    "packet_evidence",
                    "Check evidence is outside the active packet.",
                ));
            }
            next.evidence.retain(|item| {
                item.check_id != evidence.check_id || item.attempt_id != evidence.attempt_id
            });
            next.evidence.push(evidence.clone());
            next.status = if evidence.exit_code == 0 {
                let fresh_success = next.check_ids.iter().all(|required| {
                    next.evidence.iter().any(|item| {
                        item.check_id == *required
                            && item.attempt_id == evidence.attempt_id
                            && item.exit_code == 0
                    })
                });
                if fresh_success && matches!(packet.status, PacketStatus::Completed) {
                    next.reason_code = "checks_verified".into();
                    PacketStatus::Verified
                } else {
                    packet.status
                }
            } else {
                next.reason_code = "check_failed".into();
                PacketStatus::Failed
            };
        }
        PacketEventKind::ScopeViolated { paths } => {
            if !matches!(
                packet.status,
                PacketStatus::Running | PacketStatus::Completed
            ) || paths.is_empty()
                || paths.len() > 100
                || paths.iter().any(|path| {
                    path.is_empty() || path.len() > 4096 || path.chars().any(char::is_control)
                })
            {
                return Err(packet_error(
                    "packet_scope_evidence",
                    "Packet scope evidence is invalid.",
                ));
            }
            next.scope_violations = paths;
            next.status = PacketStatus::Blocked;
            next.reason_code = "scope_violated".into();
        }
        PacketEventKind::ScopeValidationFailed => {
            if !matches!(
                packet.status,
                PacketStatus::Running | PacketStatus::Completed
            ) {
                return Err(packet_error(
                    "packet_scope_evidence",
                    "Packet scope evidence is invalid.",
                ));
            }
            next.scope_violations.clear();
            next.status = PacketStatus::Blocked;
            next.reason_code = "scope_validation_failed".into();
        }
        PacketEventKind::Interrupted => {
            if !matches!(
                packet.status,
                PacketStatus::Running | PacketStatus::WaitingApproval | PacketStatus::WaitingInput
            ) {
                return Err(packet_error(
                    "packet_state",
                    "Only an active packet attempt can be interrupted.",
                ));
            }
            next.status = PacketStatus::Interrupted;
            next.reason_code = "runtime_interrupted".into();
        }
        PacketEventKind::Cancelled => {
            next.status = PacketStatus::Cancelled;
            next.reason_code = "cancelled".into();
        }
        PacketEventKind::RevisionInvalidated { revision } => {
            if revision != packet.revision {
                return Err(packet_error(
                    "packet_revision",
                    "Packet revision does not match.",
                ));
            }
            next.revision = next.revision.saturating_add(1);
            next.evidence.clear();
            next.scope_violations.clear();
            next.status = PacketStatus::Ready;
            next.reason_code = "revision_invalidated".into();
        }
    }
    Ok(next)
}
