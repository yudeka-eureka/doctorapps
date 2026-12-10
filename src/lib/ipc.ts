import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type {
  AppSettings,
  ChatMessage,
  ConversationDetail,
  ConversationSummary,
  DocumentAttachment,
  ExportDoctorBriefResponse,
  ModelOption,
  ProviderId,
  ProviderStatus,
  ScrubResult,
  StreamChunkEvent,
} from './types';

const DEV_BRIDGE_BASE = 'http://127.0.0.1:4321';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function callCommand<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauriRuntime()) {
    return invoke<T>(cmd, args);
  }

  const res = await fetch(`${DEV_BRIDGE_BASE}/api/${cmd}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(args ?? {}),
  });

  if (!res.ok) {
    const raw = await res.text();
    let msg = raw || `HTTP ${res.status}`;
    try {
      const parsed = JSON.parse(raw);
      if (typeof parsed === 'string') {
        msg = parsed;
      } else if (parsed && typeof parsed === 'object') {
        if (typeof parsed.error === 'string') msg = parsed.error;
        else if (typeof parsed.message === 'string') msg = parsed.message;
      }
    } catch {
      // keep raw text message
    }
    throw new Error(msg);
  }

  const text = await res.text();
  if (!text) {
    return undefined as T;
  }
  return JSON.parse(text) as T;
}

export function getSettings(): Promise<AppSettings> {
  return callCommand<AppSettings>('get_settings');
}

export function acceptTerms(): Promise<AppSettings> {
  return callCommand<AppSettings>('accept_terms');
}

export function updateSettings(settings: AppSettings): Promise<AppSettings> {
  return callCommand<AppSettings>('update_settings', { settings });
}

export function checkProviders(): Promise<ProviderStatus[]> {
  return callCommand<ProviderStatus[]>('check_providers');
}

export function listProviderModels(provider: ProviderId): Promise<ModelOption[]> {
  return callCommand<ModelOption[]>('list_provider_models', { provider });
}

export function listConversations(): Promise<ConversationSummary[]> {
  return callCommand<ConversationSummary[]>('list_conversations');
}

export function createConversation(title?: string | null): Promise<ConversationDetail> {
  return callCommand<ConversationDetail>('create_conversation', {
    title: title ?? null,
  });
}

export function getConversation(id: string): Promise<ConversationDetail> {
  return callCommand<ConversationDetail>('get_conversation', { id });
}

export function deleteConversation(id: string): Promise<void> {
  return callCommand<void>('delete_conversation', { id });
}

export interface IngestDocumentArgs {
  filename: string;
  bytesBase64: string;
  conversationId?: string | null;
}

export function ingestDocument(
  filenameOrArgs: string | IngestDocumentArgs,
  bytesBase64?: string,
  conversationId?: string | null
): Promise<DocumentAttachment> {
  if (typeof filenameOrArgs === 'object') {
    return callCommand<DocumentAttachment>('ingest_document', {
      filename: filenameOrArgs.filename,
      bytesBase64: filenameOrArgs.bytesBase64,
      conversationId: filenameOrArgs.conversationId ?? null,
    });
  }
  return callCommand<DocumentAttachment>('ingest_document', {
    filename: filenameOrArgs,
    bytesBase64: bytesBase64 ?? '',
    conversationId: conversationId ?? null,
  });
}

export function previewPii(text: string): Promise<ScrubResult> {
  return callCommand<ScrubResult>('preview_pii', { text });
}

export interface SendHealthMessageArgs {
  conversationId: string;
  content: string;
  provider: ProviderId;
  attachmentIds: string[];
  scrubbedOverrides?: Record<string, string> | null;
  useScrubbed: boolean;
}

export function sendHealthMessage(args: SendHealthMessageArgs): Promise<ChatMessage> {
  return callCommand<ChatMessage>('send_health_message', {
    conversationId: args.conversationId,
    content: args.content,
    provider: args.provider,
    attachmentIds: args.attachmentIds,
    scrubbedOverrides: args.scrubbedOverrides ?? null,
    useScrubbed: args.useScrubbed,
  });
}

export function exportDoctorBrief(conversationId: string): Promise<ExportDoctorBriefResponse> {
  return callCommand<ExportDoctorBriefResponse>('export_doctor_brief', { conversationId });
}

export function subscribeStreamChunks(cb: (ev: StreamChunkEvent) => void): () => void {
  if (isTauriRuntime()) {
    let disposed = false;
    let unlistenFn: (() => void) | null = null;

    listen<StreamChunkEvent>('chat-stream-chunk', (event) => {
      if (!disposed && event.payload) {
        cb(event.payload);
      }
    })
      .then((unlisten) => {
        if (disposed) {
          unlisten();
        } else {
          unlistenFn = unlisten;
        }
      })
      .catch((err) => {
        console.error('Failed to listen to Tauri chat-stream-chunk event:', err);
      });

    return () => {
      disposed = true;
      if (unlistenFn) {
        unlistenFn();
      }
    };
  }

  const es = new EventSource(`${DEV_BRIDGE_BASE}/api/events`);
  const handleData = (raw: string) => {
    if (!raw) return;
    try {
      const parsed = JSON.parse(raw) as StreamChunkEvent;
      if (parsed && typeof parsed.conversationId === 'string') {
        cb(parsed);
      }
    } catch {
      // ignore keep-alive or non-JSON events
    }
  };

  es.onmessage = (event) => handleData(event.data);
  es.addEventListener('chat-stream-chunk', (event) => {
    handleData((event as MessageEvent).data);
  });

  return () => {
    es.close();
  };
}

export function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = reader.result;
      if (typeof result !== 'string') {
        reject(new Error('Failed to encode file as base64'));
        return;
      }
      const commaIndex = result.indexOf(',');
      resolve(commaIndex >= 0 ? result.slice(commaIndex + 1) : result);
    };
    reader.onerror = () => {
      reject(reader.error ?? new Error('Failed to read file'));
    };
    reader.readAsDataURL(file);
  });
}

/**
 * Opens the print dialog for the window. Inside Tauri the webview's own `window.print()` is not
 * permitted, so the native command is used; in a browser the standard call works.
 */
export async function printWindow(): Promise<void> {
  if (isTauriRuntime()) {
    await invoke<void>('print_window');
    return;
  }
  window.print();
}
