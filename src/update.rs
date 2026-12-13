use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::app::WM_APP_UPDATE_CHECKED;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ASSET_NAME: &str = "Time.exe";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const INSTALL_SCRIPT: &str = r#"
$ErrorActionPreference='Stop'
$target='__TARGET__'
$url='__URL__'
$dir=Split-Path -Parent $target
$pending=Join-Path $dir ('.time-update-' + [guid]::NewGuid().ToString('N') + '.tmp')
$curl=Join-Path $env:SystemRoot 'System32\curl.exe'
if(-not (Test-Path -LiteralPath $curl)){ $curl='curl.exe' }
$urls=@($url,'https://edgeone.gh-proxy.org/' + $url,'https://gh-proxy.org/' + $url)
$ok=$false
foreach($u in $urls){
  if(Test-Path -LiteralPath $pending){ Remove-Item -LiteralPath $pending -Force }
  & $curl --ssl-no-revoke -sS -L -m 300 --retry 2 --retry-delay 1 -o $pending $u 2>$null
  if($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath $pending) -and (Get-Item -LiteralPath $pending).Length -gt 100000){
    $ok=$true
    break
  }
}
if(-not $ok){
  if(Test-Path -LiteralPath $pending){ Remove-Item -LiteralPath $pending -Force }
  exit 1
}
for($i=0;$i -lt 120;$i++){
  try {
    Move-Item -LiteralPath $pending -Destination $target -Force -ErrorAction Stop
    break
  } catch { Start-Sleep -Milliseconds 500 }
}
if(Test-Path -LiteralPath $pending){ exit 1 }
Start-Process -FilePath $target -WorkingDirectory $dir
"#;

#[derive(Clone, Debug)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available { latest: String, url: String },
    Error(String),
    Updating,
}

impl UpdateStatus {
    pub fn subtitle(&self) -> String {
        match self {
            Self::Idle => format!("当前版本 v{CURRENT_VERSION}"),
            Self::Checking => "正在检查 GitHub 最新版本...".to_string(),
            Self::UpToDate => format!("当前 v{CURRENT_VERSION} 已是最新版本"),
            Self::Available { latest, .. } => format!("发现新版本 v{latest}"),
            Self::Error(error) => format!("检查失败：{error}"),
            Self::Updating => "正在下载并重启，请稍候...".to_string(),
        }
    }

    pub fn button(&self) -> &'static str {
        match self {
            Self::Idle => "检查更新",
            Self::Checking => "检查中...",
            Self::UpToDate => "检查更新",
            Self::Available { .. } => "一键更新",
            Self::Error(_) => "重试",
            Self::Updating => "更新中...",
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Updating)
    }
}

pub fn start_check(host: HWND) -> Receiver<UpdateStatus> {
    let (sender, receiver) = mpsc::channel();
    let host_raw = host.0 as isize;
    std::thread::spawn(move || {
        let status = check_blocking();
        let _ = sender.send(status);
        let host = HWND(host_raw as *mut core::ffi::c_void);
        unsafe {
            let _ = PostMessageW(host, WM_APP_UPDATE_CHECKED, WPARAM(0), LPARAM(0));
        }
    });
    receiver
}

fn check_blocking() -> UpdateStatus {
    let curl = curl_path();
    let mut last_error = String::new();
    for url in [
        "https://api.github.com/repos/ZZJ-jack/Time/releases/latest",
        "https://edgeone.gh-proxy.org/https://api.github.com/repos/ZZJ-jack/Time/releases/latest",
        "https://gh-proxy.org/https://api.github.com/repos/ZZJ-jack/Time/releases/latest",
    ] {
        let output = match Command::new(&curl)
            .args([
                "--ssl-no-revoke",
                "-fsSL",
                "--connect-timeout",
                "8",
                "-m",
                "20",
                "-H",
                "User-Agent: Time-Updater",
                "-H",
                "Accept: application/vnd.github+json",
                url,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
        {
            Ok(output) => output,
            Err(error) => {
                last_error = format!("curl: {error}");
                continue;
            }
        };
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            last_error = stderr
                .trim()
                .lines()
                .last()
                .unwrap_or("网络不可用")
                .to_string();
            crate::app::debug_log(&format!("update curl {} failed: {last_error}", output.status));
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let Some(tag) = json_string(&text, "tag_name") else {
            last_error = "发布页没有可识别的版本".to_string();
            continue;
        };
        let Some(url) = json_string(&text, "browser_download_url") else {
            last_error = "发布页没有可用的安装包".to_string();
            continue;
        };
        if url.is_empty() || !url.starts_with("https://github.com/") {
            last_error = "安装包地址无效".to_string();
            continue;
        }
        let latest = tag.trim().trim_start_matches('v').to_string();
        return if is_newer(&latest, CURRENT_VERSION) {
            UpdateStatus::Available { latest, url }
        } else {
            UpdateStatus::UpToDate
        };
    }
    UpdateStatus::Error(if last_error.is_empty() {
        "无法访问 GitHub Releases".to_string()
    } else {
        format!("无法访问 GitHub Releases（{last_error}）")
    })
}

fn curl_path() -> std::path::PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let candidate = std::path::PathBuf::from(root)
            .join("System32")
            .join("curl.exe");
        if candidate.exists() {
            return candidate;
        }
    }
    std::path::PathBuf::from("curl.exe")
}

fn json_string(source: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let at = source.find(&needle)?;
    let rest = &source[at + needle.len()..];
    let colon = rest.find(':')?;
    let rest = &rest[colon + 1..];
    let start = rest.find('"')? + 1;
    let rest = &rest[start..];
    let end = rest.find('"')?;
    Some(rest[..end].replace("\\/", "/"))
}

fn version_parts(value: &str) -> Vec<u64> {
    value
        .split('.')
        .map(|part| {
            part.chars()
                .take_while(|character| character.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

fn is_newer(latest: &str, current: &str) -> bool {
    let mut latest = version_parts(latest);
    let mut current = version_parts(current);
    let length = latest.len().max(current.len());
    latest.resize(length, 0);
    current.resize(length, 0);
    latest > current
}

/// Download, replace and restart through a hidden helper. The helper tries the
/// official release URL followed by the two NPS-style acceleration mirrors.
pub fn launch_installer(url: &str) -> Result<(), String> {
    let target = std::env::current_exe().map_err(|error| format!("无法定位当前程序：{error}"))?;
    let target = target.to_string_lossy().to_string();
    let script = INSTALL_SCRIPT
        .replace("__TARGET__", &ps_literal(&target))
        .replace("__URL__", &ps_literal(url));
    let encoded = base64_utf16le(&script);
    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("无法启动更新程序：{error}"))?;
    Ok(())
}

fn ps_literal(value: &str) -> String {
    value.replace('\'', "''")
}

fn base64_utf16le(value: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(value.len() * 2 + 2);
    for unit in value.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let bits = (b0 << 16) | (b1 << 8) | b2;
        encoded.push(TABLE[((bits >> 18) & 0x3F) as usize] as char);
        encoded.push(TABLE[((bits >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            encoded.push(TABLE[((bits >> 6) & 0x3F) as usize] as char);
        } else {
            encoded.push('=');
        }
        if chunk.len() > 2 {
            encoded.push(TABLE[(bits & 0x3F) as usize] as char);
        } else {
            encoded.push('=');
        }
    }
    encoded
}
