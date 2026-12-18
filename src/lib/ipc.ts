import { invoke } from "@tauri-apps/api/core";

export interface WindowConfig {
  width: number;
  height: number;
  always_on_top: boolean;
  start_hidden: boolean;
}

export interface AppearanceConfig {
  theme: string;
  opacity: number;
  dynamic_tint: boolean;
}

export interface LlmConfig {
  provider: string;
  model: string;
  temperature: number;
  max_history_messages: number;
}

export interface ContextConfig {
  enabled: boolean;
  include_mpris: boolean;
  include_active_window: boolean;
  include_system_stats: boolean;
  blocked_window_keywords: string[];
  max_clipboard_chars: number;
}

export interface ProactiveConfig {
  enabled: boolean;
  poll_interval_secs: number;
  global_cooldown_mins: number;
  cpu_temp_threshold_c: number;
  ram_percent_threshold: number;
  late_night_start_hour: number;
  late_night_end_hour: number;
  pause_on_fullscreen: boolean;
  desktop_notifications: boolean;
}

export interface ActionsConfig {
  enabled: boolean;
  auto_allow_read_tools: boolean;
  allowed_apps: string[];
  always_allowed_actions: string[];
  notes_dir: string | null;
}

export interface MemoryConfig {
  enabled: boolean;
  extract_every_n_user_messages: number;
  max_injected_memories: number;
  enable_rolling_summary: boolean;
  summarize_every_n_overflow_messages: number;
  max_summary_chars: number;
}

export interface OpenAiCompatConfig {
  base_url: string;
  model: string;
}

export interface ResourceGuardConfig {
  enabled: boolean;
  check_interval_secs: number;
  enter_debounce_secs: number;
  exit_debounce_secs: number;
  detect_fullscreen: boolean;
  fullscreen_ignore_classes: string[];
  heavy_processes: string[];
  unload_ollama_vram: boolean;
  pause_background_llm: boolean;
}

export interface OverlayConfig {
  enabled: boolean;
  mode: "pill" | "events_only" | string;
  auto_hide_bubble_secs: number;
}

export interface AppConfig {
  window: WindowConfig;
  appearance: AppearanceConfig;
  llm: LlmConfig;
  context: ContextConfig;
  proactive: ProactiveConfig;
  actions: ActionsConfig;
  memory: MemoryConfig;
  openai_compat: OpenAiCompatConfig;
  resource_guard: ResourceGuardConfig;
  overlay: OverlayConfig;
}

export interface ApiKeyStatus {
  has_api_key: boolean;
  source: "env" | "file" | "none" | string;
  masked_preview: string | null;
}

export interface ReplyPreview {
  id: string;
  sender: string;
  snippet: string;
}

export interface MessageRecord {
  id: string;
  session_id: string;
  role: "user" | "assistant" | string;
  character_id: string | null;
  content: string;
  emotion: string | null;
  sticker: string | null;
  reply_to_id: string | null;
  reply_to_preview: ReplyPreview | null;
  has_image: boolean;
  attachment_note: string | null;
  created_at: number;
}

export interface ChatHistoryPayload {
  session_id: string;
  title: string;
  messages: MessageRecord[];
  welcome_message: string;
}

export interface PendingActionPayload {
  sends_to_provider: boolean;
  id: string;
  action: string;
  label: string;
  target_summary: string;
  reason: string;
  expires_at: number;
}

export interface LiveCardHint {
  kind: "media" | "timer" | string;
  title: string;
  subtitle: string;
}

export interface ActionExecutionResult {
  action_id: string;
  status: "executed" | "requested" | "rejected" | "failed" | string;
  message: string;
  live_card_hint?: LiveCardHint | null;
  download_job_id?: string;
}

export interface DownloadSnapshot {
  id: string;
  video_id: string;
  status: "queued" | "downloading" | "merging" | "saved" | "cancelled" | "failed";
  revision: number;
  percent: number | null;
  message: string;
  filename: string | null;
  title: string | null;
}

export function listDownloads(): Promise<DownloadSnapshot[]> {
  return invoke("list_downloads");
}

export function cancelDownload(id: string): Promise<void> {
  return invoke("cancel_download", { id });
}

export function dismissDownload(id: string): Promise<void> {
  return invoke("dismiss_download", { id });
}

export function showDownloadFolder(id: string): Promise<void> {
  return invoke("show_download_folder", { id });
}

export interface DirectControlStatus {
  ok: boolean;
  status_text: string;
}

export interface FailedSummary {
  id: string;
  output: string;
  error: string;
}

export type InvestigationCard =
  | { phase: "check"; id: string; source: string; target: string; reason: string }
  | {
      phase: "preview";
      id: string;
      provider: string;
      question: string;
      prediction: string;
      observation: { source: string; observed_at: number; data: string; clipped: boolean };
    }
  | { phase: "finding"; message: string };

export async function resumeReadTurn(id: string, alwaysAllow?: boolean, streamId?: string) {
  return invoke<{
    messages: MessageRecord[];
    failed_summary: FailedSummary | null;
    investigation: InvestigationCard | null;
  }>(
    "resume_read_turn", { id, alwaysAllow: alwaysAllow ?? null, streamId: streamId ?? null },
  );
}

export interface SendMessagePayload {
  investigation: InvestigationCard | null;
  failed_summary: FailedSummary | null;
  session_id: string;
  user_message: MessageRecord;
  assistant_messages: MessageRecord[];
  emotion: string;
  pending_action: PendingActionPayload | null;
  auto_executed_action: ActionExecutionResult | null;
  ambient_preview: AmbientContextPreview | null;
}

export interface StreamBubbleEvent {
  stream_id: string;
  index: number;
  content: string;
  emotion: string;
}

export interface ToolStatusEvent {
  stream_id: string | null;
  label: string;
}

export interface BootstrapAppStatePayload {
  config: AppConfig;
  config_path: string;
  api_key_status: ApiKeyStatus;
  provider_settings: ProviderSettingsPayload;
  focus_state: FocusSnapshot;
  resource_guard_state: ResourceGuardSnapshot;
  overlay_state: OverlayStateSnapshot;
  chat_history: ChatHistoryPayload;
}

export interface OverlayStateSnapshot {
  enabled: boolean;
  mode: "pill" | "events_only" | string;
  auto_hide_bubble_secs: number;
  ui_state: "idle" | "bubble" | "quick_ask" | string;
  suppressed_by_guard: boolean;
  visible: boolean;
  emotion: string;
}

export interface PeekActionChip {
  id: string;
  label: string;
  action_kind: "media" | "timer" | string;
  command: string;
}

export interface PeekBubbleEvent {
  session_id: string;
  text: string;
  emotion: string;
  trigger_kind: string;
  auto_hide_secs: number;
  chips?: PeekActionChip[];
}

export interface EmotionChangedEvent {
  emotion: string;
}

export interface FocusSnapshot {
  enabled: boolean;
  until_timestamp: number | null;
  remaining_secs: number | null;
}

export interface ResourceGuardSnapshot {
  active: boolean;
  mode: "auto" | "manual_on" | "manual_off" | string;
  reason: string | null;
  vram_unloaded: boolean;
  updated_at_ms: number;
}

export interface ProactiveMessageEvent {
  session_id: string;
  messages: MessageRecord[];
  emotion: string;
  trigger_kind: string;
}

export interface MemoryItem {
  id: string;
  category: "preference" | "project" | "habit" | "personal" | string;
  content: string;
  importance: number;
  created_at: number;
  updated_at: number;
}

export interface SessionSummaryInfo {
  session_id: string;
  summary: string | null;
  summarized_until_rowid: number;
  summary_updated_at: number | null;
}

export interface SearchMessageHit {
  id: string;
  session_id: string;
  role: "user" | "assistant" | string;
  content_snippet: string;
  emotion: string | null;
  created_at: number;
}

export interface ProviderSettingsPayload {
  active_provider: "gemini" | "openai_compat" | string;
  gemini_model: string;
  openai_base_url: string;
  openai_model: string;
  gemini_key_status: ApiKeyStatus;
  openai_key_status: ApiKeyStatus;
  active_model_display: string;
}

export interface UpdateProviderRequest {
  active_provider: "gemini" | "openai_compat";
  gemini_model: string;
  openai_base_url: string;
  openai_model: string;
  openai_api_key?: string | null;
  clear_openai_key?: boolean;
}

export interface LocalOllamaModel {
  name: string;
  size_bytes: number | null;
}

export interface MprisContext {
  status: string;
  player: string;
  artist: string;
  title: string;
}

export interface ActiveWindowContext {
  class: string;
  title: string;
  redacted: boolean;
}

export interface SystemStatsContext {
  ram_used_gib: number | null;
  ram_total_gib: number | null;
  ram_used_percent: number | null;
  cpu_temp_c: number | null;
  gpu_temp_c: number | null;
}

export interface LinuxContextSnapshot {
  mpris: MprisContext | null;
  active_window: ActiveWindowContext | null;
  system: SystemStatsContext | null;
}

export interface AmbientContextPreview {
  enabled: boolean;
  mpris_summary: string | null;
  window_summary: string | null;
  system_summary: string | null;
  snapshot: LinuxContextSnapshot;
}

export interface ClipboardPayload {
  text: string;
  char_count: number;
  truncated: boolean;
}

export interface ScreenshotCapture {
  data_base64: string;
  mime_type: string;
  width: number;
  height: number;
  size_bytes: number;
}

export interface ImageAttachmentInput {
  data_base64: string;
  mime_type: string;
  width?: number;
  height?: number;
}

export interface SendMessageOptions {
  content: string;
  replyToId?: string | null;
  includeAmbientContext?: boolean;
  clipboardText?: string | null;
  image?: ImageAttachmentInput | null;
  streamId?: string | null;
  source?: "main" | "peek" | null;
}

export async function bootstrapAppState(historyLimit?: number): Promise<BootstrapAppStatePayload> {
  return invoke<BootstrapAppStatePayload>("bootstrap_app_state", { historyLimit });
}

export async function getConfig(): Promise<AppConfig> {
  return invoke<AppConfig>("get_config");
}

export async function getConfigPath(): Promise<string> {
  return invoke<string>("get_config_path");
}

export async function toggleWindow(): Promise<boolean> {
  return invoke<boolean>("toggle_window");
}

export async function hideWindow(): Promise<void> {
  return invoke<void>("hide_window");
}

export async function showWindow(): Promise<void> {
  return invoke<void>("show_window");
}

export async function getApiKeyStatus(): Promise<ApiKeyStatus> {
  return invoke<ApiKeyStatus>("get_api_key_status");
}

export async function setApiKey(apiKey: string): Promise<ApiKeyStatus> {
  return invoke<ApiKeyStatus>("set_api_key", { apiKey });
}

export async function clearApiKey(): Promise<ApiKeyStatus> {
  return invoke<ApiKeyStatus>("clear_api_key");
}

export async function loadChatHistory(limit?: number): Promise<ChatHistoryPayload> {
  return invoke<ChatHistoryPayload>("load_chat_history", { limit });
}

export async function sendMessage(options: SendMessageOptions): Promise<SendMessagePayload> {
  return invoke<SendMessagePayload>("send_message", {
    content: options.content,
    replyToId: options.replyToId ?? null,
    includeAmbientContext: options.includeAmbientContext ?? null,
    clipboardText: options.clipboardText ?? null,
    image: options.image ?? null,
    streamId: options.streamId ?? null,
    source: options.source ?? null,
  });
}

export async function cancelChatGeneration(streamId?: string | null): Promise<boolean> {
  return invoke<boolean>("cancel_chat_generation", { streamId: streamId ?? null });
}

export async function resetChatSession(): Promise<ChatHistoryPayload> {
  return invoke<ChatHistoryPayload>("reset_chat_session");
}

export async function loadChatHistoryIncluding(
  messageId: string,
  defaultLimit?: number,
): Promise<ChatHistoryPayload> {
  return invoke<ChatHistoryPayload>("load_chat_history_including", {
    messageId,
    defaultLimit,
  });
}

export async function searchMessages(
  query: string,
  limit?: number,
): Promise<SearchMessageHit[]> {
  return invoke<SearchMessageHit[]>("search_messages", { query, limit });
}

export async function getAmbientContextPreview(
  forceRefresh = false,
): Promise<AmbientContextPreview> {
  return invoke<AmbientContextPreview>("get_ambient_context_preview", { forceRefresh });
}

export async function readClipboardText(): Promise<ClipboardPayload> {
  return invoke<ClipboardPayload>("read_clipboard_text");
}

export async function captureScreenshot(
  mode: "region" | "screen",
): Promise<ScreenshotCapture | null> {
  return invoke<ScreenshotCapture | null>("capture_screenshot", { mode });
}

export async function getFocusState(): Promise<FocusSnapshot> {
  return invoke<FocusSnapshot>("get_focus_state");
}

export async function setFocusMode(
  enabled: boolean,
  durationMins?: number | null,
): Promise<FocusSnapshot> {
  return invoke<FocusSnapshot>("set_focus_mode", {
    enabled,
    durationMins: durationMins ?? null,
  });
}

export type DownloadQuality = "standard" | "ultra_hd";

export async function confirmLocalAction(
  actionId: string,
  alwaysAllow = false,
  downloadQuality?: DownloadQuality,
): Promise<ActionExecutionResult> {
  return invoke<ActionExecutionResult>("confirm_local_action", {
    actionId,
    alwaysAllow,
    downloadQuality,
  });
}

export async function rejectLocalAction(actionId: string): Promise<ActionExecutionResult> {
  return invoke<ActionExecutionResult>("reject_local_action", { actionId });
}

export async function runDirectMediaControl(
  command: "play_pause" | "next" | "previous",
): Promise<DirectControlStatus> {
  return invoke<DirectControlStatus>("run_direct_media_control", { command });
}

export async function runDirectTimerControl(
  command: "start_5m_break" | "pomodoro" | "stop" | "skip" | "add_5m" | "status",
): Promise<DirectControlStatus> {
  return invoke<DirectControlStatus>("run_direct_timer_control", { command });
}

export async function triggerProactiveTest(
  kind: "high_thermal_or_ram" | "late_night_care" | "gentle_checkin",
): Promise<ProactiveMessageEvent> {
  return invoke<ProactiveMessageEvent>("trigger_proactive_test", { kind });
}

export async function listMemories(): Promise<MemoryItem[]> {
  return invoke<MemoryItem[]>("list_memories");
}

export async function addMemory(
  category: string,
  content: string,
  importance: number,
): Promise<MemoryItem> {
  return invoke<MemoryItem>("add_memory", { category, content, importance });
}

export async function updateMemory(
  id: string,
  category: string,
  content: string,
  importance: number,
): Promise<MemoryItem> {
  return invoke<MemoryItem>("update_memory", { id, category, content, importance });
}

export async function deleteMemory(id: string): Promise<void> {
  return invoke<void>("delete_memory", { id });
}

export async function deduplicateMemories(): Promise<number> {
  return invoke<number>("deduplicate_memories");
}

export async function getSessionSummary(): Promise<SessionSummaryInfo> {
  return invoke<SessionSummaryInfo>("get_session_summary");
}

export async function clearSessionSummary(): Promise<SessionSummaryInfo> {
  return invoke<SessionSummaryInfo>("clear_session_summary");
}

export async function summarizeSessionNow(): Promise<boolean> {
  return invoke<boolean>("summarize_session_now");
}

export async function extractMemoriesNow(): Promise<number> {
  return invoke<number>("extract_memories_now");
}

export async function getProviderSettings(): Promise<ProviderSettingsPayload> {
  return invoke<ProviderSettingsPayload>("get_provider_settings");
}

export async function listLocalOllamaModels(): Promise<LocalOllamaModel[]> {
  return invoke<LocalOllamaModel[]>("list_local_ollama_models");
}

export async function updateProviderSettings(
  payload: UpdateProviderRequest,
): Promise<ProviderSettingsPayload> {
  return invoke<ProviderSettingsPayload>("update_provider_settings", { payload });
}

export async function getResourceGuardState(): Promise<ResourceGuardSnapshot> {
  return invoke<ResourceGuardSnapshot>("get_resource_guard_state");
}

export async function setResourceGuardMode(
  mode: "auto" | "manual_on" | "manual_off",
): Promise<ResourceGuardSnapshot> {
  return invoke<ResourceGuardSnapshot>("set_resource_guard_mode", { mode });
}

export async function setContextEnabled(enabled: boolean): Promise<void> {
  return invoke<void>("set_context_enabled", { enabled });
}

export async function setDynamicTint(enabled: boolean): Promise<AppConfig> {
  return invoke<AppConfig>("set_dynamic_tint", { enabled });
}

export async function getOverlayState(): Promise<OverlayStateSnapshot> {
  return invoke<OverlayStateSnapshot>("get_overlay_state");
}

export async function setOverlayEnabled(
  enabled: boolean,
  mode?: "pill" | "events_only" | null,
): Promise<OverlayStateSnapshot> {
  return invoke<OverlayStateSnapshot>("set_overlay_enabled", {
    enabled,
    mode: mode ?? null,
  });
}

export async function setPeekUiState(
  state: "idle" | "bubble" | "quick_ask",
  heightHint?: number | null,
): Promise<OverlayStateSnapshot> {
  return invoke<OverlayStateSnapshot>("set_peek_ui_state", {
    state,
    heightHint: heightHint ?? null,
  });
}

export async function openMainFromPeek(): Promise<void> {
  return invoke<void>("open_main_from_peek");
}

export async function togglePeekQuickAsk(): Promise<void> {
  return invoke<void>("toggle_peek_quick_ask");
}

type SkillChoice = "save" | "run" | "delete";
export type SkillCard =
  | { kind: "list"; entries: { id: string; name: string; steps: string[] }[] }
  | { kind: "review"; id: string; choice: SkillChoice; name: string; steps: string[]; instruction: string | null; launches: number[]; approved: number[] }
  | { kind: "result"; lines: string[] };

export type SkillDecision =
  | { deleteId: string }
  | { id: string; step: number; selected: boolean }
  | { id: string; choice: SkillChoice | "cancel" };

export function skillCommand(text: string, streamId: string) {
  return invoke<SkillCard>("skill_command", { text, streamId });
}

export function skillDecision(decision: SkillDecision) {
  return invoke<SkillCard>("skill_decision", { decision });
}
