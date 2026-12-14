use crate::secrets::{
    clear_gemini_api_key, get_api_key_status_info, save_gemini_api_key, ApiKeyStatus,
};

#[tauri::command]
pub fn get_api_key_status() -> Result<ApiKeyStatus, String> {
    get_api_key_status_info()
}

#[tauri::command]
pub fn set_api_key(api_key: String) -> Result<ApiKeyStatus, String> {
    save_gemini_api_key(&api_key)
}

#[tauri::command]
pub fn clear_api_key() -> Result<ApiKeyStatus, String> {
    clear_gemini_api_key()
}
