use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::app::WM_APP_UPDATE_CHECKED;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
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

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System.Windows.Forms;
public sealed class TimeUpdateForm : Form {
    protected override CreateParams CreateParams {
        get { var cp=base.CreateParams; cp.ClassStyle |= 0x00020000; return cp; }
    }
    public TimeUpdateForm() {
        DoubleBuffered=true;
        SetStyle(ControlStyles.AllPaintingInWmPaint|ControlStyles.OptimizedDoubleBuffer|ControlStyles.UserPaint,true);
    }
}
"@ -ReferencedAssemblies System.Windows.Forms,System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

$bg=[System.Drawing.ColorTranslator]::FromHtml('#101114')
$logoBg=[System.Drawing.ColorTranslator]::FromHtml('#191A1E')
$border=[System.Drawing.ColorTranslator]::FromHtml('#2D2F35')
$paper=[System.Drawing.ColorTranslator]::FromHtml('#F4F5F7')
$signal=[System.Drawing.ColorTranslator]::FromHtml('#FF5A36')
$muted=[System.Drawing.ColorTranslator]::FromHtml('#A0A3AA')
$faint=[System.Drawing.ColorTranslator]::FromHtml('#73767D')
$track=[System.Drawing.ColorTranslator]::FromHtml('#282A2F')
$danger=[System.Drawing.ColorTranslator]::FromHtml('#E08585')
$badge=[System.Drawing.ColorTranslator]::FromHtml('#1B1D21')

function New-RoundPath {
    param([single]$x,[single]$y,[single]$w,[single]$h,[single]$r)
    $p=New-Object System.Drawing.Drawing2D.GraphicsPath
    $d=$r*2
    $p.AddArc($x,$y,$d,$d,180,90)
    $p.AddArc($x+$w-$d,$y,$d,$d,270,90)
    $p.AddArc($x+$w-$d,$y+$h-$d,$d,$d,0,90)
    $p.AddArc($x,$y+$h-$d,$d,$d,90,90)
    $p.CloseFigure()
    return $p
}
function New-Glow {
    param([single]$x,[single]$y,[single]$w,[single]$h,[int]$alpha,[int]$r,[int]$g,[int]$b)
    $p=New-Object System.Drawing.Drawing2D.GraphicsPath
    $p.AddEllipse($x,$y,$w,$h)
    $br=New-Object System.Drawing.Drawing2D.PathGradientBrush($p)
    $br.CenterColor=[System.Drawing.Color]::FromArgb($alpha,$r,$g,$b)
    $br.SurroundColors=[System.Drawing.Color[]]@([System.Drawing.Color]::FromArgb(0,$r,$g,$b))
    return @($p,$br)
}

$form=New-Object TimeUpdateForm
$form.FormBorderStyle='None'
$form.StartPosition='CenterScreen'
$form.TopMost=$true
$form.ShowInTaskbar=$false
$form.BackColor=$bg
$form.ClientSize=New-Object System.Drawing.Size(560,330)
$form.Region=New-Object System.Drawing.Region((New-RoundPath 0 0 560 330 22))

$fontTitle=New-Object System.Drawing.Font('Microsoft YaHei UI',24,[System.Drawing.FontStyle]::Bold,[System.Drawing.GraphicsUnit]::Pixel)
$fontSub=New-Object System.Drawing.Font('Microsoft YaHei UI',13,[System.Drawing.FontStyle]::Regular,[System.Drawing.GraphicsUnit]::Pixel)
$fontStatus=New-Object System.Drawing.Font('Microsoft YaHei UI',13,[System.Drawing.FontStyle]::Regular,[System.Drawing.GraphicsUnit]::Pixel)
$fontSmall=New-Object System.Drawing.Font('Microsoft YaHei UI',11,[System.Drawing.FontStyle]::Regular,[System.Drawing.GraphicsUnit]::Pixel)
$fontBadge=New-Object System.Drawing.Font('Microsoft YaHei UI',10,[System.Drawing.FontStyle]::Regular,[System.Drawing.GraphicsUnit]::Pixel)
$fontButton=New-Object System.Drawing.Font('Microsoft YaHei UI',12,[System.Drawing.FontStyle]::Regular,[System.Drawing.GraphicsUnit]::Pixel)

$brushPaper=New-Object System.Drawing.SolidBrush($paper)
$brushSignal=New-Object System.Drawing.SolidBrush($signal)
$brushMuted=New-Object System.Drawing.SolidBrush($muted)
$brushFaint=New-Object System.Drawing.SolidBrush($faint)
$brushTrack=New-Object System.Drawing.SolidBrush($track)
$brushLogo=New-Object System.Drawing.SolidBrush($logoBg)
$brushBadge=New-Object System.Drawing.SolidBrush($badge)
$brushDanger=New-Object System.Drawing.SolidBrush($danger)
$brushCometSoft=New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(95,255,90,54))
$brushCometFaint=New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(32,255,90,54))
$brushDot=New-Object System.Drawing.SolidBrush($signal)
$penBorder=New-Object System.Drawing.Pen($border,1)
$penDivider=New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(70,45,47,53),1)
$penSpin=New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(150,255,90,54),1.5)

$logoPath=New-RoundPath 40 38 72 72 18
$bar1=New-RoundPath 54 53 10 42 3
$bar2=New-RoundPath 71 53 10 42 3
$bar3=New-RoundPath 88 53 10 42 3
$badgePath=New-RoundPath 444 46 76 24 8
$trackPath=New-RoundPath 40 172 480 6 3
$borderPath=New-RoundPath 0.5 0.5 559 329 21
$buttonRect=New-Object System.Drawing.Rectangle(420,250,100,34)
$buttonPath=New-RoundPath 420 250 100 34 10
$warmGlow=New-Glow 330 -190 420 420 42 255 90 54
$coolGlow=New-Glow -190 160 420 420 26 96 122 158

$fmtCenter=New-Object System.Drawing.StringFormat
$fmtCenter.Alignment=[System.Drawing.StringAlignment]::Center
$fmtCenter.LineAlignment=[System.Drawing.StringAlignment]::Center
$fmtRight=New-Object System.Drawing.StringFormat
$fmtRight.Alignment=[System.Drawing.StringAlignment]::Far
$fmtRight.LineAlignment=[System.Drawing.StringAlignment]::Center

$script:state='download'
$script:urlIndex=0
$script:download=$null
$script:installTries=0
$script:offset=-160
$script:spin=0
$script:btnHover=$false
$script:title='正在更新 Time'
$script:subtitle='新版本正在下载，请稍候'
$script:status='正在获取更新'
$script:phase='连接更新服务'
$script:hint='下载完成后会自动替换并重启 Time'

$anim=New-Object System.Windows.Forms.Timer
$anim.Interval=30
$anim.Add_Tick({
    if($script:state -eq 'download' -or $script:state -eq 'install'){
        $script:offset+=9
        if($script:offset -gt 520){ $script:offset=-160 }
        $script:spin=($script:spin+4)%360
        $form.Invalidate()
    }
})

$poll=New-Object System.Windows.Forms.Timer
$poll.Interval=250
$poll.Add_Tick({
    if($script:state -eq 'download'){
        if($null -ne $script:download -and $script:download.HasExited){
            $code=$script:download.ExitCode
            $script:download=$null
            $ok=($code -eq 0) -and (Test-Path -LiteralPath $pending) -and ((Get-Item -LiteralPath $pending).Length -gt 100000)
            if($ok){
                $script:state='install'
                $script:subtitle='正在安装新版本'
                $script:status='正在安装更新'
                $script:phase='即将完成'
                $script:hint='正在替换程序文件，请稍候'
                $script:installTries=0
                $form.Invalidate()
            } else {
                Start-Download
            }
        }
    } elseif($script:state -eq 'install'){
        try {
            Move-Item -LiteralPath $pending -Destination $target -Force -ErrorAction Stop
            $script:state='done'
            $script:title='更新完成'
            $script:subtitle='新版本已准备就绪'
            $script:status='正在重新启动 Time'
            $script:phase=''
            $script:hint='马上就好'
            $anim.Stop()
            $poll.Stop()
            $form.Invalidate()
            Start-Process -FilePath $target -WorkingDirectory $dir
            $finish.Start()
        } catch {
            $script:installTries++
            if($script:installTries -gt 200){
                Show-Error '替换文件失败，请手动打开 Time 重试。'
            }
        }
    }
})

$finish=New-Object System.Windows.Forms.Timer
$finish.Interval=900
$finish.Add_Tick({
    $finish.Stop()
    $form.Close()
})

function Start-Download {
    if($script:state -ne 'download'){ return }
    if($script:urlIndex -ge $urls.Count){
        Show-Error '下载失败，请检查网络后重试。'
        return
    }
    $u=$urls[$script:urlIndex]
    $script:urlIndex++
    if($script:urlIndex -gt 1){
        $script:status='正在尝试加速线路'
    } else {
        $script:status='正在下载新版本'
    }
    $script:phase="线路 $($script:urlIndex) / $($urls.Count)"
    $script:hint='下载完成后会自动替换并重启 Time'
    if(Test-Path -LiteralPath $pending){ Remove-Item -LiteralPath $pending -Force }
    $form.Invalidate()
    try {
        $script:download=Start-Process -FilePath $curl -ArgumentList @('--ssl-no-revoke','-fsSL','-L','-m','300','--retry','2','--retry-delay','1','-o',$pending,$u) -PassThru -WindowStyle Hidden
    } catch {
        Show-Error '无法启动下载程序。'
    }
}

function Show-Error {
    param([string]$text)
    $script:state='error'
    $script:title='更新未完成'
    $script:subtitle='旧版本仍然可用'
    $script:status='更新失败'
    $script:detail=$text
    $anim.Stop()
    $poll.Stop()
    if(Test-Path -LiteralPath $pending){ Remove-Item -LiteralPath $pending -Force }
    $form.Invalidate()
}

$form.Add_Paint({
    param($sender,$e)
    $g=$e.Graphics
    $g.SmoothingMode=[System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint=[System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
    $g.Clear($bg)
    $g.FillPath($warmGlow[1],$warmGlow[0])
    $g.FillPath($coolGlow[1],$coolGlow[0])
    $g.DrawPath($penBorder,$borderPath)
    $g.FillPath($brushLogo,$logoPath)
    $g.DrawPath($penBorder,$logoPath)
    $g.FillPath($brushPaper,$bar1)
    $g.FillPath($brushPaper,$bar2)
    $g.FillPath($brushSignal,$bar3)
    if($script:state -ne 'error'){ $g.DrawArc($penSpin,24,22,104,104,$script:spin,80) }
    $g.FillPath($brushBadge,$badgePath)
    $g.DrawPath($penBorder,$badgePath)
    $g.DrawString('自动更新',$fontBadge,$brushFaint,(New-Object System.Drawing.RectangleF(444,46,76,24)),$fmtCenter)
    $g.DrawString($script:title,$fontTitle,$brushPaper,132,40)
    $g.DrawString($script:subtitle,$fontSub,$brushMuted,132,82)
    $dotAlpha=165
    $brushDot.Color=[System.Drawing.Color]::FromArgb($dotAlpha,255,90,54)
    $g.FillEllipse($brushDot,40,139,6,6)
    $g.DrawString($script:status,$fontStatus,$brushPaper,54,134)
    $g.DrawString($script:phase,$fontSmall,$brushFaint,(New-Object System.Drawing.RectangleF(300,135,220,20)),$fmtRight)
    $g.FillPath($brushTrack,$trackPath)
    if($script:state -eq 'error'){
        $g.FillPath($brushDanger,$trackPath)
    } elseif($script:state -eq 'done'){
        $g.FillPath($brushSignal,$trackPath)
    } else {
        $g.SetClip((New-Object System.Drawing.RectangleF(40,172,480,6)))
        $x=40+$script:offset
        $g.FillRectangle($brushCometFaint,($x-44),172,44,6)
        $g.FillRectangle($brushCometSoft,($x-20),172,20,6)
        $g.FillRectangle($brushSignal,$x,172,110,6)
        $g.ResetClip()
    }
    if($script:state -eq 'error'){
        $g.DrawString($script:detail,$fontSmall,$brushDanger,40,198)
        if($script:btnHover){ $g.FillPath($brushSignal,$buttonPath); $textBrush=$brushPaper } else { $g.FillPath($brushPaper,$buttonPath); $textBrush=$brushLogo }
        $g.DrawString('关闭',$fontButton,$textBrush,(New-Object System.Drawing.RectangleF(420,250,100,34)),$fmtCenter)
    } else {
        $g.DrawString($script:hint,$fontSmall,$brushFaint,40,198)
        $g.DrawLine($penDivider,40,246,520,246)
        $g.DrawString('Time · 自动更新',$fontSmall,$brushFaint,40,260)
        $g.DrawString('请勿关闭此窗口',$fontSmall,$brushFaint,(New-Object System.Drawing.RectangleF(320,260,200,20)),$fmtRight)
    }
})

$form.Add_MouseMove({
    param($sender,$e)
    if($script:state -eq 'error'){
        $over=$buttonRect.Contains($e.Location)
        if($over -ne $script:btnHover){
            $script:btnHover=$over
            if($over){ $form.Cursor=[System.Windows.Forms.Cursors]::Hand } else { $form.Cursor=[System.Windows.Forms.Cursors]::Default }
            $form.Invalidate()
        }
    }
})
$form.Add_MouseClick({
    param($sender,$e)
    if($script:state -eq 'error' -and $buttonRect.Contains($e.Location)){ $form.Close() }
})
$form.Add_Shown({
    $anim.Start()
    $poll.Start()
    Start-Download
})
$form.Add_FormClosed({
    if($script:state -ne 'done' -and (Test-Path -LiteralPath $pending)){
        Remove-Item -LiteralPath $pending -Force -ErrorAction SilentlyContinue
    }
})

[System.Windows.Forms.Application]::Run($form)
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
