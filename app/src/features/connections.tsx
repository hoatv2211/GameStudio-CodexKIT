import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Button,
  Checkbox,
  Field,
  Input,
  MessageBar,
  MessageBarBody,
  Select,
  Tab,
  TabList,
} from '@fluentui/react-components';
import {
  ArrowSync24Regular,
  PlugConnected24Regular,
  Save24Regular,
  ShieldLock24Regular,
} from '@fluentui/react-icons';
import type {
  ConnectionStatus,
  McpProbeRequest,
  ProjectRecord,
  ProviderPreset,
  ProviderProbeRequest,
  SafeResult,
} from '../types';

type ConnectionView = 'provider' | 'mcp';

interface ConnectionsPanelProps {
  providers: ProviderPreset[];
  projects: ProjectRecord[];
  native: boolean;
  onSaveProvider(input: Omit<ProviderPreset, 'id' | 'updatedAt'>): Promise<void>;
  onProbeProvider(request: ProviderProbeRequest): Promise<SafeResult>;
  onProbeMcp(request: McpProbeRequest): Promise<SafeResult>;
  onStatusChange(status: ConnectionStatus): void;
}

const defaultResult: SafeResult = {
  status: 'unconfigured',
  detail: 'Chưa cấu hình endpoint.',
  capabilities: [],
};

function StatusNotice({ result }: { result: SafeResult }) {
  const intent = result.status === 'failed' ? 'error' : result.status === 'connected' ? 'success' : 'info';
  return (
    <MessageBar intent={intent} className="status-notice">
      <MessageBarBody>
        <strong>{result.status === 'connected' ? 'Đã kết nối' : result.status === 'failed' ? 'Kiểm tra thất bại' : 'Chưa xác minh'}</strong>
        <span>{result.detail}</span>
        {result.capabilities && result.capabilities.length > 0 && (
          <span>Capabilities: {result.capabilities.join(', ')}</span>
        )}
      </MessageBarBody>
    </MessageBar>
  );
}

export function ConnectionsPanel({
  providers,
  projects,
  native,
  onSaveProvider,
  onProbeProvider,
  onProbeMcp,
  onStatusChange,
}: ConnectionsPanelProps) {
  const [view, setView] = useState<ConnectionView>('provider');
  const latest = providers[0];
  const [name, setName] = useState(latest?.name ?? '');
  const [baseUrl, setBaseUrl] = useState(latest?.baseUrl ?? '');
  const [model, setModel] = useState(latest?.model ?? '');
  const [credential, setCredential] = useState('');
  const [generationProbe, setGenerationProbe] = useState(false);
  const [mcpEndpoint, setMcpEndpoint] = useState('');
  const [projectId, setProjectId] = useState('');
  const [providerResult, setProviderResult] = useState<SafeResult>(defaultResult);
  const [mcpResult, setMcpResult] = useState<SafeResult>(defaultResult);
  const [pending, setPending] = useState<'save' | 'provider' | 'mcp' | null>(null);
  const providerAttempt = useRef(0);
  const mcpAttempt = useRef(0);
  const selectedProject = useMemo(() => projects.find((item) => item.id === projectId), [projectId, projects]);

  useEffect(() => () => {
    providerAttempt.current += 1;
    mcpAttempt.current += 1;
  }, []);

  function resetProviderResult(configured = Boolean(baseUrl || model)) {
    providerAttempt.current += 1;
    setPending((current) => current === 'provider' ? null : current);
    const status: ConnectionStatus = configured ? 'unverified' : 'unconfigured';
    setProviderResult({ status, detail: 'Cấu hình đã đổi. Cần kiểm tra lại.', capabilities: [] });
    onStatusChange(status);
  }

  function resetMcpResult(configured: boolean) {
    mcpAttempt.current += 1;
    setPending((current) => current === 'mcp' ? null : current);
    setMcpResult({ status: configured ? 'unverified' : 'unconfigured', detail: 'Cấu hình MCP đã đổi. Cần kiểm tra lại.', capabilities: [] });
  }

  async function save(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setPending('save');
    try {
      await onSaveProvider({ name: name.trim(), baseUrl: baseUrl.trim(), model: model.trim(), protocol: 'openai-compatible' });
      setProviderResult({ status: 'unverified', detail: 'Preset đã lưu không kèm credential. Hãy chạy kiểm tra kết nối.', capabilities: [] });
      onStatusChange('unverified');
    } catch {
      setProviderResult({ status: 'failed', detail: 'Không thể lưu preset. Kiểm tra tên, URL và model.', capabilities: [] });
      onStatusChange('failed');
    } finally {
      setPending(null);
    }
  }

  async function probeProvider() {
    const attempt = ++providerAttempt.current;
    setPending('provider');
    try {
      const result = await onProbeProvider({
        baseUrl: baseUrl.trim(),
        model: model.trim(),
        credential: credential || undefined,
        generationProbe,
      });
      if (providerAttempt.current === attempt) {
        setProviderResult(result);
        onStatusChange(result.status);
      }
    } catch {
      if (providerAttempt.current !== attempt) return;
      const result: SafeResult = { status: 'failed', detail: 'Không thể hoàn tất kiểm tra provider.', capabilities: [] };
      setProviderResult(result);
      onStatusChange(result.status);
    } finally {
      if (providerAttempt.current === attempt) setPending(null);
    }
  }

  function cancelProvider() {
    providerAttempt.current += 1;
    setPending(null);
    setProviderResult({ status: 'unverified', detail: 'Đã hủy kiểm tra. Cấu hình chưa được xác minh.', capabilities: [] });
    onStatusChange('unverified');
  }

  async function probeMcp() {
    const attempt = ++mcpAttempt.current;
    setPending('mcp');
    try {
      const result = await onProbeMcp({ endpoint: mcpEndpoint.trim(), projectId: projectId || undefined });
      if (mcpAttempt.current === attempt) setMcpResult(result);
    } catch {
      if (mcpAttempt.current === attempt) setMcpResult({ status: 'failed', detail: 'Không thể hoàn tất bắt tay MCP.', capabilities: [] });
    } finally {
      if (mcpAttempt.current === attempt) setPending(null);
    }
  }

  function cancelMcp() {
    mcpAttempt.current += 1;
    setPending(null);
    setMcpResult({ status: 'unverified', detail: 'Đã hủy bắt tay. MCP chưa được xác minh.', capabilities: [] });
  }

  return (
    <section className="workspace-panel" aria-labelledby="connections-title">
      <header className="panel-heading">
        <div>
          <p className="section-kicker">Provider và engine bridge</p>
          <h1 id="connections-title">Kết nối</h1>
          <p>Kiểm tra từng capability. Kết nối chat không tự cấp quyền thực thi.</p>
        </div>
      </header>

      <TabList selectedValue={view} onTabSelect={(_, data) => setView(data.value as ConnectionView)}>
        <Tab value="provider">AI Provider</Tab>
        <Tab value="mcp">Unity MCP</Tab>
      </TabList>

      {view === 'provider' ? (
        <div className="connection-layout">
          <form className="connection-form" onSubmit={save}>
            <Field label="Tên preset" required>
              <Input value={name} onChange={(_, data) => { setName(data.value); }} required />
            </Field>
            <Field label="Base URL" hint="HTTPS, hoặc localhost/HTTP loopback cho gateway local." required>
              <Input value={baseUrl} onChange={(_, data) => { setBaseUrl(data.value); setCredential(''); resetProviderResult(Boolean(data.value || model)); }} placeholder="https://gateway.example/v1" required />
            </Field>
            <Field label="Model" required>
              <Input value={model} onChange={(_, data) => { setModel(data.value); resetProviderResult(Boolean(baseUrl || data.value)); }} placeholder="model-id" required />
            </Field>
            <Field label="Credential phiên" hint="Chỉ giữ trong phiên hiện tại. Không được ghi vào workspace.">
              <Input type="password" value={credential} onChange={(_, data) => { setCredential(data.value); resetProviderResult(Boolean(baseUrl || model)); }} autoComplete="off" />
            </Field>
            <Checkbox
              checked={generationProbe}
              onChange={(_, data) => { setGenerationProbe(Boolean(data.checked)); resetProviderResult(Boolean(baseUrl || model)); }}
              label="Chạy probe sinh nội dung nhỏ (có thể tính phí)"
            />
            <div className="form-actions split-actions">
              <Button type="submit" icon={<Save24Regular />} disabled={pending !== null || !name.trim() || !baseUrl.trim() || !model.trim()}>
                Lưu preset
              </Button>
              <Button type="button" appearance="primary" icon={<ArrowSync24Regular />} onClick={pending === 'provider' ? cancelProvider : probeProvider} disabled={(pending !== null && pending !== 'provider') || !baseUrl.trim() || !model.trim()}>
                {pending === 'provider' ? 'Hủy kiểm tra' : 'Kiểm tra provider'}
              </Button>
            </div>
          </form>
          <aside className="connection-status" aria-label="Trạng thái provider">
            <div className="security-note">
              <ShieldLock24Regular aria-hidden="true" />
              <div><strong>Credential theo phiên</strong><span>Preset lưu tên, URL và model. Secret không được lưu cùng dữ liệu app.</span></div>
            </div>
            <StatusNotice result={providerResult} />
          </aside>
        </div>
      ) : (
        <div className="connection-layout">
          <div className="connection-form">
            <Field label="MCP endpoint" hint="Foundation hỗ trợ Streamable HTTP read-only." required>
              <Input value={mcpEndpoint} onChange={(_, data) => { setMcpEndpoint(data.value); resetMcpResult(Boolean(data.value)); }} placeholder="http://127.0.0.1:8080/mcp" />
            </Field>
            <Field label="Project cần đối chiếu">
              <Select value={projectId} onChange={(_, data) => { setProjectId(data.value); resetMcpResult(Boolean(mcpEndpoint)); }}>
                <option value="">Không chọn project</option>
                {projects.map((project) => <option key={project.id} value={project.id}>{project.name}</option>)}
              </Select>
            </Field>
            <Button appearance="primary" icon={<PlugConnected24Regular />} onClick={pending === 'mcp' ? cancelMcp : probeMcp} disabled={(pending !== null && pending !== 'mcp') || !mcpEndpoint.trim()}>
              {pending === 'mcp' ? 'Hủy bắt tay' : 'Kiểm tra Unity MCP'}
            </Button>
          </div>
          <aside className="connection-status" aria-label="Trạng thái Unity MCP">
            <div className="security-note">
              <ShieldLock24Regular aria-hidden="true" />
              <div>
                <strong>Chỉ đọc</strong>
                <span>{selectedProject ? `Đối chiếu identity với ${selectedProject.name}.` : 'Chưa chọn project để đối chiếu identity.'}</span>
              </div>
            </div>
            {!native && <MessageBar intent="warning"><MessageBarBody>Web preview không gọi MCP. Mở app Windows để kiểm tra.</MessageBarBody></MessageBar>}
            <StatusNotice result={mcpResult} />
          </aside>
        </div>
      )}
    </section>
  );
}
