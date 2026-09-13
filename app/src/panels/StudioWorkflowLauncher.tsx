import { useId, useState } from 'react';
import { Button, Field, Select } from '@fluentui/react-components';
import { useI18n } from '../i18n';
import type { Locale, RuntimeId } from '../types';

export interface StudioWorkflowLauncherProps {
  onChoose: (prompt: string) => void;
  onPreparePacket?: (draft: WorkflowPacketDraft) => void;
  disabled?: boolean;
}

export interface WorkflowPacketDraft {
  title: string;
  prompt: string;
  allowedPaths: string[];
  checkIds: string[];
  runtime?: RuntimeId;
}

type Phase = 'concept' | 'prototype' | 'vertical-slice' | 'production' | 'qa-playtest' | 'release-liveops';
type Scope = 'prototype' | 'midcore';
interface WorkflowCopy {
  title: string;
  phase: string;
  scope: string;
  deliverables: string;
  prepare: string;
  preparePacket: string;
  hint: string;
  packetHint: string;
  phases: Record<Phase, { label: string; deliverables: string }>;
  scopes: Record<Scope, { label: string; brief: string }>;
  instructions: string[];
}

const copy: Record<Locale, WorkflowCopy> = {
  'en-US': {
    title: 'Studio workflow', phase: 'Phase', scope: 'Scope', deliverables: 'Deliverables', prepare: 'Prepare task', preparePacket: 'Use in execution packet',
    hint: 'Creates an editable draft in the composer. Nothing runs until you send it.',
    packetHint: 'Fills the execution packet on the left. Review its scope and checks before creating it.',
    phases: {
      concept: { label: 'Concept', deliverables: 'Concept brief; audience and core loop; feasibility risks.' },
      prototype: { label: 'Prototype', deliverables: 'Playable core loop; placeholder assets; playtest questions.' },
      'vertical-slice': { label: 'Vertical slice', deliverables: 'Representative polished slice; art/audio targets; performance budget.' },
      production: { label: 'Production', deliverables: 'Owned work packets; content pipeline; milestone and dependency plan.' },
      'qa-playtest': { label: 'QA/playtest', deliverables: 'Test matrix; playtest evidence; defect triage and exit criteria.' },
      'release-liveops': { label: 'Release/liveops', deliverables: 'Release checklist; rollback plan; telemetry and liveops handoff.' },
    },
    scopes: {
      prototype: { label: 'Prototype', brief: 'Timebox one core loop, use placeholder art/audio, and test the riskiest assumption. Defer production systems unless essential to this phase.' },
      midcore: { label: 'Midcore', brief: 'Bound one milestone; assess progression, economy, content cadence, performance, retention and liveops needs without expanding into a full-game implementation.' },
    },
    instructions: [
      'Prepare an editable task brief: planning only, not execution. Plan only the selected phase; do not automatically advance the lifecycle.',
      'Inspect the existing project and its instructions, engine, assets, constraints and current evidence before proposing changes. Ask for missing goals, platform, budget or timeline; do not invent project facts.',
      'Choose installed skills and studio roles from the actual installed catalog after inspecting their definitions and availability. Explain fit and missing capabilities; never invent IDs. Do not claim roles are loaded or a pipeline is complete.',
      'Cover design, art, audio, engineering, QA, production and product as appropriate to this phase and scope. Name an accountable discipline for each deliverable; explain any not-applicable coverage.',
      'Define bounded work packets, owned files/assets, read-only and forbidden scope, dependencies, timebox, one writer per artifact, named reviewer and approval gates. Separate planning from execution; stop for human approval before mutation, destructive actions, external services, spending or publishing.',
      'Specify acceptance evidence: criteria, test/build/playtest commands or checks, expected artifacts and paths, risks, rollback and handoff. Label observed results Verified, assumptions Unverified and unavailable prerequisites BLOCKED; never fabricate completion. End with the next bounded task for review and approval.',
    ],
  },
  'vi-VN': {
    title: 'Quy trình Studio', phase: 'Giai đoạn', scope: 'Quy mô', deliverables: 'Đầu ra', prepare: 'Chuẩn bị tác vụ', preparePacket: 'Dùng cho packet thực thi',
    hint: 'Tạo bản nháp có thể sửa trong ô soạn thảo. Chưa chạy gì cho đến khi bạn gửi.',
    packetHint: 'Điền vào packet thực thi bên trái. Hãy kiểm tra phạm vi và bước nghiệm thu trước khi tạo.',
    phases: {
      concept: { label: 'Ý tưởng', deliverables: 'Bản mô tả ý tưởng; người chơi và vòng lặp chính; rủi ro khả thi.' },
      prototype: { label: 'Bản mẫu', deliverables: 'Vòng lặp chính chơi được; tài nguyên tạm; câu hỏi chơi thử.' },
      'vertical-slice': { label: 'Lát cắt hoàn chỉnh', deliverables: 'Lát cắt đại diện được trau chuốt; mục tiêu hình ảnh/âm thanh; ngân sách hiệu năng.' },
      production: { label: 'Sản xuất', deliverables: 'Gói việc có chủ sở hữu; quy trình nội dung; kế hoạch cột mốc và phụ thuộc.' },
      'qa-playtest': { label: 'QA / chơi thử', deliverables: 'Ma trận kiểm thử; bằng chứng chơi thử; phân loại lỗi và tiêu chí kết thúc.' },
      'release-liveops': { label: 'Phát hành / vận hành', deliverables: 'Danh sách phát hành; kế hoạch khôi phục; bàn giao đo lường và vận hành.' },
    },
    scopes: {
      prototype: { label: 'Bản mẫu', brief: 'Giới hạn thời gian cho một vòng lặp chính, dùng hình ảnh/âm thanh tạm và kiểm chứng giả định rủi ro nhất. Hoãn hệ thống sản xuất chưa thiết yếu cho giai đoạn này.' },
      midcore: { label: 'Midcore', brief: 'Giới hạn một cột mốc; đánh giá tiến trình, kinh tế, nhịp nội dung, hiệu năng, giữ chân người chơi và nhu cầu vận hành; không mở rộng thành triển khai toàn bộ game.' },
    },
    instructions: [
      'Chỉ lập kế hoạch: chuẩn bị bản mô tả tác vụ có thể sửa, không thực thi. Chỉ lập kế hoạch cho giai đoạn đã chọn; không tự chuyển sang giai đoạn tiếp theo.',
      'Kiểm tra dự án hiện có cùng chỉ dẫn, engine, tài nguyên, ràng buộc và bằng chứng hiện tại trước khi đề xuất thay đổi. Hỏi nếu thiếu mục tiêu, nền tảng, ngân sách hoặc thời hạn; không bịa thông tin dự án.',
      'Chọn kỹ năng và vai trò studio từ catalog thực tế đã cài đặt sau khi đọc định nghĩa và kiểm tra khả dụng. Giải thích độ phù hợp và năng lực còn thiếu; không bịa ID. Không khẳng định đã nạp vai trò hoặc hoàn tất quy trình.',
      'Bao phủ thiết kế, mỹ thuật, âm thanh, kỹ thuật, QA, sản xuất và sản phẩm phù hợp với giai đoạn và quy mô. Chỉ rõ bộ phận chịu trách nhiệm cho mỗi đầu ra; giải thích phần không áp dụng.',
      'Xác định gói việc giới hạn, tệp/tài nguyên sở hữu, phạm vi chỉ đọc và cấm sửa, phụ thuộc, thời hạn, một người ghi cho mỗi tài nguyên, người duyệt và cổng phê duyệt. Tách kế hoạch khỏi thực thi; dừng xin phê duyệt của con người trước khi sửa đổi, phá hủy, dùng dịch vụ ngoài, chi tiền hoặc phát hành.',
      'Nêu bằng chứng nghiệm thu: tiêu chí, lệnh hoặc bước kiểm thử/build/chơi thử, đầu ra và đường dẫn dự kiến, rủi ro, khôi phục và bàn giao. Gắn nhãn Verified cho kết quả quan sát, Unverified cho giả định và BLOCKED cho điều kiện còn thiếu; không bịa trạng thái hoàn tất. Kết thúc bằng tác vụ tiếp theo có giới hạn để xem xét và phê duyệt.',
    ],
  },
};

/** Prepares a composer draft only; runtime execution belongs to the host. */
export function StudioWorkflowLauncher({ onChoose, onPreparePacket, disabled = false }: StudioWorkflowLauncherProps) {
  const { locale } = useI18n();
  const text = copy[locale];
  const [phase, setPhase] = useState<Phase>('concept');
  const [scope, setScope] = useState<Scope>('prototype');
  const id = useId();
  const selectedPhase = text.phases[phase];

  function buildPrompt() {
    return [
      text.instructions[0],
      `${text.phase}: ${selectedPhase.label}`,
      `${text.scope}: ${text.scopes[scope].label}. ${text.scopes[scope].brief}`,
      `${text.deliverables}: ${selectedPhase.deliverables}`,
      ...text.instructions.slice(1),
    ].join('\n\n');
  }

  function prepareTask() {
    if (disabled) return;
    onChoose(buildPrompt());
  }

  function preparePacket() {
    if (disabled || !onPreparePacket) return;
    onPreparePacket({
      title: selectedPhase.label,
      prompt: buildPrompt(),
      allowedPaths: [],
      checkIds: ['python_unittest'],
      runtime: 'openai-compatible',
    });
  }

  return (
    <section className="studio-workflow-launcher" aria-labelledby={`${id}-title`}>
      <strong id={`${id}-title`}>{text.title}</strong>
      <div className="studio-workflow-controls">
        <Field label={text.phase} size="small">
          <Select size="small" value={phase} disabled={disabled} onChange={(_, data) => setPhase(data.value as Phase)}>
            {(Object.keys(text.phases) as Phase[]).map((key) => <option key={key} value={key}>{text.phases[key].label}</option>)}
          </Select>
        </Field>
        <Field label={text.scope} size="small">
          <Select size="small" value={scope} disabled={disabled} onChange={(_, data) => setScope(data.value as Scope)}>
            {(Object.keys(text.scopes) as Scope[]).map((key) => <option key={key} value={key}>{text.scopes[key].label}</option>)}
          </Select>
        </Field>
      </div>
      <p className="studio-workflow-deliverables" aria-live="polite"><strong>{text.deliverables}: </strong><span>{selectedPhase.deliverables}</span></p>
      <p className="bounded-notice" id={`${id}-hint`}>{onPreparePacket ? text.packetHint : text.hint}</p>
      {!onPreparePacket && <Button type="button" size="small" appearance="secondary" disabled={disabled} aria-describedby={`${id}-hint`} onClick={prepareTask}>{text.prepare}</Button>}
      {onPreparePacket && <Button type="button" size="small" appearance="primary" disabled={disabled} aria-describedby={`${id}-hint`} onClick={preparePacket}>{text.preparePacket}</Button>}
    </section>
  );
}
