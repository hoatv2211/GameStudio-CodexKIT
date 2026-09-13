import { useEffect, useRef, useState } from 'react';
import { milestoneBridge, type MilestoneBridge, type MilestonePlan, type PacketStatus } from './bridge';

export function MilestonesPanel({ projectId, locale, api = milestoneBridge }: {
  projectId: string; locale: string; api?: MilestoneBridge;
}) {
  // Project key remount ensures drafts and in-flight responses never cross projects.
  return <ProjectPlan key={projectId} projectId={projectId} locale={locale} api={api} />;
}

function ProjectPlan({ projectId, locale, api }: { projectId: string; locale: string; api: MilestoneBridge }) {
  const vi = locale === 'vi-VN';
  const [plan, setPlan] = useState<MilestonePlan | null>(null);
  const [busy, setBusy] = useState(true);
  const [dirty, setDirty] = useState(false);
  const [error, setError] = useState(false);
  const [saved, setSaved] = useState(false);
  const [reload, setReload] = useState(0);
  const alive = useRef(false);
  const lock = useRef(false);
  useEffect(() => {
    alive.current = true;
    let current = true;
    setBusy(true); setError(false);
    void api.load(projectId).then((value) => {
      if (current) { setPlan(value); setDirty(false); }
    }).catch(() => { if (current) { setError(true); setPlan(null); } })
      .finally(() => { if (current) setBusy(false); });
    return () => { current = false; alive.current = false; };
  }, [api, projectId, reload]);

  function edit(next: MilestonePlan) { setPlan(next); setDirty(true); setSaved(false); }
  async function save() {
    if (!plan || lock.current) return;
    lock.current = true; setBusy(true); setError(false); setSaved(false);
    try {
      const persisted = await api.save({ projectId, expectedRevision: plan.revision, milestones: plan.milestones });
      if (alive.current) { setPlan(persisted); setDirty(false); setSaved(true); }
    } catch { if (alive.current) setError(true); }
    finally { lock.current = false; if (alive.current) setBusy(false); }
  }
  const label = vi ? 'Cột mốc & gói công việc' : 'Milestones & work packets';
  return <section aria-label={label} style={{ padding: 16, overflow: 'auto' }}>
    <h2>{label}</h2>
    <p>{vi ? 'Kế hoạch thủ công được lưu trên máy. Chưa có DAG, pipeline tài sản hoặc tự chạy runtime. Hoàn tất là trạng thái tự khai báo, không phải bằng chứng kiểm thử.' : 'Local manual planning. No DAG, asset pipeline or runtime execution. Done is self-reported, not test evidence.'}</p>
    {busy && <p role="status">{vi ? 'Đang xử lý…' : 'Working…'}</p>}
    {error && <p role="alert">{vi ? 'Không thể tải/lưu. Bản nháp chưa được xác nhận lưu. Bản xem trước không hỗ trợ; nếu có xung đột, tải lại trước khi sửa.' : 'Could not load/save. Draft is not confirmed saved. Preview is unsupported; on conflict reload before editing.'}</p>}
    {saved && <p role="status">{vi ? 'Đã lưu trên máy.' : 'Saved locally.'}</p>}
    <button disabled={busy} onClick={() => {
      if (!dirty || window.confirm(vi ? 'Bỏ bản nháp và tải lại?' : 'Discard draft and reload?')) { setSaved(false); setReload(x => x + 1); }
    }}>{vi ? 'Tải lại' : 'Reload'}</button>
    {plan && <fieldset disabled={busy}>
      <legend>{vi ? 'Kế hoạch dự án' : 'Project plan'} · {plan.revision}</legend>
      {plan.milestones.length === 0 && <p>{vi ? 'Chưa có cột mốc.' : 'No milestones yet.'}</p>}
      {plan.milestones.map((milestone, mi) => <article key={milestone.id}>
        <label>{vi ? 'Tên cột mốc' : 'Milestone title'}
          <input maxLength={200} value={milestone.title} onChange={e => edit({ ...plan, milestones: plan.milestones.map((m, i) => i === mi ? { ...m, title: e.target.value } : m) })} />
        </label>
        <p>{milestone.packets.filter(p => p.status === 'done').length}/{milestone.packets.length} {vi ? 'gói hoàn tất (tự khai báo)' : 'packets done (self-reported)'}</p>
        {milestone.packets.map((packet, pi) => {
          const change = (patch: Partial<typeof packet>) => edit({ ...plan, milestones: plan.milestones.map((m, i) => i === mi ? { ...m, packets: m.packets.map((p, j) => j === pi ? { ...p, ...patch } : p) } : m) });
          return <div key={packet.id}>
            <label>{vi ? 'Tên gói' : 'Packet title'}<input maxLength={200} value={packet.title} onChange={e => change({ title: e.target.value })} /></label>
            <label>{vi ? 'Tiêu chí nghiệm thu' : 'Acceptance criteria'}<input maxLength={2000} value={packet.acceptance} onChange={e => change({ acceptance: e.target.value })} /></label>
            <label>{vi ? 'Trạng thái' : 'Status'}<select value={packet.status} onChange={e => change({ status: e.target.value as PacketStatus })}>
              <option value="planned">{vi ? 'Dự kiến' : 'Planned'}</option><option value="inProgress">{vi ? 'Đang làm' : 'In progress'}</option><option value="blocked">{vi ? 'Bị chặn' : 'Blocked'}</option><option value="done">{vi ? 'Hoàn tất' : 'Done'}</option>
            </select></label>
          </div>;
        })}
        <button disabled={milestone.packets.length >= 50} onClick={() => edit({ ...plan, milestones: plan.milestones.map((m, i) => i === mi ? { ...m, packets: [...m.packets, { id: crypto.randomUUID(), title: '', acceptance: '', status: 'planned' }] } : m) })}>{vi ? 'Thêm gói' : 'Add packet'}</button>
      </article>)}
      <button disabled={plan.milestones.length >= 50} onClick={() => edit({ ...plan, milestones: [...plan.milestones, { id: crypto.randomUUID(), title: '', packets: [] }] })}>{vi ? 'Thêm cột mốc' : 'Add milestone'}</button>
      <button disabled={!dirty || plan.milestones.some(m => !m.title.trim() || m.packets.some(p => !p.title.trim() || !p.acceptance.trim()))} onClick={() => void save()}>{vi ? 'Lưu kế hoạch' : 'Save plan'}</button>
    </fieldset>}
  </section>;
}
