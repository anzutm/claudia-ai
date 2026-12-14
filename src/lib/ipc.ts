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
}

export interface ProviderConfig {
  active: string;
  model: string;
}

export interface AppConfig {
  window: WindowConfig;
  appearance: AppearanceConfig;
  provider: ProviderConfig;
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
