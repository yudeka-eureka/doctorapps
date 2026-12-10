export type ProviderId = 'antigravity' | 'claude' | 'codex' | 'gemini';

export interface ProviderStatus {
  id: ProviderId;
  name: string;
  binary: string;
  installed: boolean;
  authenticated: boolean;
  reachable: boolean;
  version: string | null;
  statusMessage: string;
}

export interface AppSettings {
  termsAccepted: boolean;
  termsAcceptedAt: string | null;
  selectedProvider: ProviderId;
  piiScrubbingEnabled: boolean;
  /** Model chosen per provider slug; a missing entry means the CLI's own default. */
  selectedModels?: Record<string, string>;
}

export interface ModelOption {
  id: string;
  label: string;
}

export interface RedactionItem {
  category: string;
  original: string;
  placeholder: string;
  count: number;
}

export interface ScrubResult {
  scrubbedText: string;
  items: RedactionItem[];
  hasPii: boolean;
}

export interface DocumentAttachment {
  id: string;
  conversationId: string | null;
  filename: string;
  fileType: string;
  rawText: string;
  scrubbedText: string;
  redactions: RedactionItem[];
  charCount: number;
  createdAt: string;
}

export interface ChatMessage {
  id: string;
  conversationId: string;
  role: 'user' | 'assistant' | string;
  content: string;
  provider: string | null;
  /** Model identifier reported by the provider CLI; null when the CLI does not report one. */
  model?: string | null;
  attachmentIds: string[];
  disclaimerAppended: boolean;
  createdAt: string;
}

export interface ConversationSummary {
  id: string;
  title: string;
  updatedAt: string;
  messageCount: number;
  lastProvider: string | null;
}

export interface ConversationDetail {
  id: string;
  title: string;
  createdAt: string;
  updatedAt: string;
  messages: ChatMessage[];
  documents: DocumentAttachment[];
}

export interface StreamChunkEvent {
  conversationId: string;
  messageId: string;
  delta: string;
  done: boolean;
  error: string | null;
}

export interface ExportDoctorBriefResponse {
  title: string;
  markdown: string;
}
