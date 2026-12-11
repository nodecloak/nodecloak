import {Info, LoaderCircle, Trash2} from 'lucide-react';
import type {ClaudeCleanupItem, ClaudeCleanupKind, ClaudeCleanupPreview} from './bridge';
import {t} from './i18n';

function statusLabel(item: ClaudeCleanupItem, completed: boolean) {
  switch (item.status) {
    case 'ready': return t(`可清理 ${item.count} 个文件`);
    case 'cleared': return t(`已清理 ${item.count} 个文件`);
    case 'missing': return t(completed ? '文件已不存在' : '未找到可清理的文件');
    case 'skipped': return t('已跳过');
    case 'failed': return item.count && completed
      ? t(`已清理 ${item.count} 个文件，部分处理失败`)
      : t(completed ? '清理失败' : '读取失败');
  }
}

export default function ClaudeCleanupDialog({preview, results, error, busy, onClose, onConfirm}: {
  preview: ClaudeCleanupPreview;
  results?: ClaudeCleanupItem[];
  error?: string;
  busy: boolean;
  onClose: () => void;
  onConfirm: (kinds: ClaudeCleanupKind[]) => void;
}) {
  const ready = preview.items.filter(item => item.status === 'ready').map(item => item.kind);
  return <>
    <span className="modal-feature"><Trash2 size={24}/></span>
    <h2 id="modal-title">{t(results ? 'Claude Code 清理结果' : '清理 Claude Code 本地数据？')}</h2>
    <p className="modal-subtitle">{t('保留登录状态、设置、会话记录和项目文件。')}</p>
    <div className="path-card"><span>{t('配置保存位置')}</span><code>{preview.directory}</code></div>
    <ul className="profile-batch-review" aria-live={results ? 'polite' : undefined}>
      {(results ?? preview.items).map(item => <li key={item.kind}>
        <div>
          <strong>{t(item.kind === 'debug' ? '调试日志' : '用量统计缓存')}</strong>
          <div><code>{item.kind === 'debug' ? 'debug/<session-id>.txt' : 'stats-cache.json'}</code></div>
          {item.detail && <div className="profile-field-hint">{t(item.detail)}</div>}
        </div>
        <small>{statusLabel(item, Boolean(results))}</small>
      </li>)}
    </ul>
    {!results && ready.length > 0 && <div className="notice"><Info size={17}/><p>{t('请先保存工作并退出 Claude Code。清理后无法找回这些调试日志，用量统计缓存会重新生成。')}</p></div>}
    {error && <p className="profile-error" role="alert">{t(error)}</p>}
    <div className="modal-actions">
      <button className="button secondary" disabled={busy} onClick={onClose}>{t(results || !ready.length ? '知道了' : '取消')}</button>
      {!results && ready.length > 0 && <button className="button danger" disabled={busy} onClick={() => onConfirm(ready)}>
        {busy && <LoaderCircle className="spin" size={15}/>}{t(busy ? '正在清理' : '确认清理')}
      </button>}
    </div>
  </>;
}
