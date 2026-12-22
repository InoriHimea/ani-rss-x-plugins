use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::slice;

pub const ABI_VERSION: i32 = 1;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EnvelopeRequest {
    #[serde(default = "default_abi")]
    pub abi: i32,
    #[serde(rename = "requestId", default)]
    pub request_id: String,
    pub method: String,
    #[serde(default)]
    pub config: BTreeMap<String, Value>,
    #[serde(default)]
    pub payload: BTreeMap<String, Value>,
}

fn default_abi() -> i32 {
    ABI_VERSION
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EnvelopeResponse {
    pub ok: bool,
    pub data: Option<Value>,
    pub error: Option<String>,
}

impl EnvelopeResponse {
    pub fn ok<T: Serialize>(data: T) -> Self {
        match serde_json::to_value(data) {
            Ok(v) => Self {
                ok: true,
                data: Some(v),
                error: None,
            },
            Err(e) => Self::err(format!("serialize response error: {e}")),
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(msg.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostHttpRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(rename = "timeoutMs", skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostHttpResponse {
    pub status: i32,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RssSourceCatalog {
    #[serde(default)]
    pub seasons: Vec<RssSourceSeason>,
    #[serde(default)]
    pub weeks: Vec<RssSourceWeek>,
    #[serde(rename = "totalItem", default)]
    pub total_item: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RssSourceSeason {
    pub value: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RssSourceWeek {
    #[serde(rename = "weekLabel")]
    pub week_label: String,
    #[serde(default)]
    pub items: Vec<RssSourceAnimeItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RssSourceAnimeItem {
    pub id: String,
    #[serde(rename = "bgmId", skip_serializing_if = "Option::is_none")]
    pub bgm_id: Option<String>,
    #[serde(rename = "bgmUrl", skip_serializing_if = "Option::is_none")]
    pub bgm_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exists: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RssSourceGroup {
    pub id: String,
    pub name: String,
    pub rss: String,
    #[serde(rename = "bgmId", skip_serializing_if = "Option::is_none")]
    pub bgm_id: Option<String>,
    #[serde(rename = "bgmUrl", skip_serializing_if = "Option::is_none")]
    pub bgm_url: Option<String>,
    #[serde(rename = "animeKey", skip_serializing_if = "Option::is_none")]
    pub anime_key: Option<String>,
    #[serde(rename = "updateDay", skip_serializing_if = "Option::is_none")]
    pub update_day: Option<String>,
    #[serde(default)]
    pub items: Vec<RssSourceItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RssSourceItem {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magnet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torrent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<i64>,
    #[serde(rename = "formatSize", skip_serializing_if = "Option::is_none")]
    pub format_size: Option<String>,
    #[serde(rename = "publishedAt", skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
}

/// Host capability trait so plugin logic can be unit-tested on native host and run via WASM imports on wasm32.
pub trait HostClient {
    fn log(&self, level: &str, message: &str);
    fn http_fetch(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String>;
    fn kv_get(&self, key: &str) -> Option<String>;
    fn kv_set(&self, key: &str, value: Option<&str>);
}

#[cfg(target_arch = "wasm32")]
mod wasm_imports {
    #[link(wasm_import_module = "ani_host")]
    extern "C" {
        pub fn host_log(level_ptr: i32, level_len: i32, msg_ptr: i32, msg_len: i32);
        pub fn host_http_fetch(req_ptr: i32, req_len: i32) -> i64;
        pub fn host_kv_get(key_ptr: i32, key_len: i32) -> i64;
        pub fn host_kv_set(key_ptr: i32, key_len: i32, val_ptr: i32, val_len: i32);
    }
}

pub struct WasmHost;

impl HostClient for WasmHost {
    #[cfg(target_arch = "wasm32")]
    fn log(&self, level: &str, message: &str) {
        unsafe {
            wasm_imports::host_log(
                level.as_ptr() as i32,
                level.len() as i32,
                message.as_ptr() as i32,
                message.len() as i32,
            );
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn log(&self, _level: &str, _message: &str) {}

    #[cfg(target_arch = "wasm32")]
    fn http_fetch(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        let req_json = serde_json::to_string(req).map_err(|e| e.to_string())?;
        let packed = unsafe {
            wasm_imports::host_http_fetch(req_json.as_ptr() as i32, req_json.len() as i32)
        };
        let (ptr, len) = unpack_ptr_len(packed);
        if len <= 0 {
            return Err("empty response from host_http_fetch".to_string());
        }
        let bytes = unsafe { slice::from_raw_parts(ptr as *const u8, len as usize) };
        let parsed = serde_json::from_slice::<HostHttpResponse>(bytes)
            .map_err(|e| format!("decode host_http_fetch response error: {e}"));
        ani_free_impl(ptr, len);
        parsed
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn http_fetch(&self, _req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        Err("WasmHost::http_fetch is only available on wasm32".to_string())
    }

    #[cfg(target_arch = "wasm32")]
    fn kv_get(&self, key: &str) -> Option<String> {
        let packed = unsafe { wasm_imports::host_kv_get(key.as_ptr() as i32, key.len() as i32) };
        if packed == 0 {
            return None;
        }
        let (ptr, len) = unpack_ptr_len(packed);
        if len <= 0 {
            return None;
        }
        let bytes = unsafe { slice::from_raw_parts(ptr as *const u8, len as usize) };
        let val = String::from_utf8(bytes.to_vec()).ok();
        ani_free_impl(ptr, len);
        val
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn kv_get(&self, _key: &str) -> Option<String> {
        None
    }

    #[cfg(target_arch = "wasm32")]
    fn kv_set(&self, key: &str, value: Option<&str>) {
        unsafe {
            match value {
                Some(v) => wasm_imports::host_kv_set(
                    key.as_ptr() as i32,
                    key.len() as i32,
                    v.as_ptr() as i32,
                    v.len() as i32,
                ),
                None => wasm_imports::host_kv_set(key.as_ptr() as i32, key.len() as i32, 0, -1),
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn kv_set(&self, _key: &str, _value: Option<&str>) {}
}

pub fn pack_ptr_len(ptr: i32, len: i32) -> i64 {
    ((ptr as u32 as u64) << 32 | (len as u32 as u64)) as i64
}

pub fn unpack_ptr_len(packed: i64) -> (i32, i32) {
    let ptr = ((packed as u64) >> 32) as i32;
    let len = (packed as u32) as i32;
    (ptr, len)
}

pub fn ani_alloc_impl(len: i32) -> i32 {
    if len <= 0 {
        return 0;
    }
    let mut buf = Vec::<u8>::with_capacity(len as usize);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr as i32
}

pub fn ani_free_impl(ptr: i32, len: i32) {
    if ptr == 0 || len <= 0 {
        return;
    }
    unsafe {
        let _ = Vec::from_raw_parts(ptr as *mut u8, 0, len as usize);
    }
}

pub fn dispatch_wasm_invoke<F>(req_ptr: i32, req_len: i32, handler: F) -> i64
where
    F: FnOnce(EnvelopeRequest, &dyn HostClient) -> EnvelopeResponse,
{
    let response = if req_ptr == 0 || req_len <= 0 {
        EnvelopeResponse::err("empty request envelope")
    } else {
        let bytes = unsafe { slice::from_raw_parts(req_ptr as *const u8, req_len as usize) };
        match serde_json::from_slice::<EnvelopeRequest>(bytes) {
            Ok(req) => handler(req, &WasmHost),
            Err(e) => EnvelopeResponse::err(format!("invalid request json: {e}")),
        }
    };

    let out = serde_json::to_vec(&response)
        .unwrap_or_else(|_| b"{\"ok\":false,\"data\":null,\"error\":\"encode failed\"}".to_vec());
    let len = out.len() as i32;
    let ptr = ani_alloc_impl(len);
    if ptr != 0 && len > 0 {
        unsafe {
            std::ptr::copy_nonoverlapping(out.as_ptr(), ptr as *mut u8, len as usize);
        }
    }
    pack_ptr_len(ptr, len)
}

#[macro_export]
macro_rules! export_ani_plugin {
    ($handler:path) => {
        #[no_mangle]
        pub extern "C" fn ani_abi_version() -> i32 {
            $crate::ABI_VERSION
        }

        #[no_mangle]
        pub extern "C" fn ani_alloc(len: i32) -> i32 {
            $crate::ani_alloc_impl(len)
        }

        #[no_mangle]
        pub extern "C" fn ani_free(ptr: i32, len: i32) {
            $crate::ani_free_impl(ptr, len);
        }

        #[no_mangle]
        pub extern "C" fn ani_invoke(req_ptr: i32, req_len: i32) -> i64 {
            $crate::dispatch_wasm_invoke(req_ptr, req_len, $handler)
        }
    };
}
