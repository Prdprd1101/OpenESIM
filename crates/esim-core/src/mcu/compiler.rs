//! GCC / Clang C++ Dynamic Library Compiler with Content-Hash Cache & Error Line Parser.

use crate::linter::LintDiagnostic;
use crate::mcu::abi::{ABI_VERSION, ARDUINO_SHIM_H, ESIM_ABI_H, STM32_HAL_SHIM_H};
use std::fs;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static COMPILE_SEQ: AtomicU64 = AtomicU64::new(1);
static HEADER_WRITE_LOCK: Mutex<()> = Mutex::new(());
static COMPILER_CACHE: OnceLock<Option<PathBuf>> = OnceLock::new();

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct CompiledFirmware {
    pub dll_path: PathBuf,
    pub content_hash: String,
    pub cache_hit: bool,
}

/// Locate a local C++ compiler (`g++` or `clang++`) in `PATH` or common Windows MSYS2/LLVM paths.
/// Cached per process via `OnceLock` and invoked with `CREATE_NO_WINDOW` on Windows.
pub fn find_cpp_compiler() -> Option<PathBuf> {
    COMPILER_CACHE
        .get_or_init(|| {
            let candidates: &[&str] = if cfg!(windows) {
                &[
                    "g++",
                    "clang++",
                    r"C:\msys64\ucrt64\bin\g++.exe",
                    r"C:\msys64\mingw64\bin\g++.exe",
                    r"C:\Program Files\LLVM\bin\clang++.exe",
                ]
            } else if cfg!(target_os = "macos") {
                &["g++", "clang++", "/usr/bin/clang++", "/opt/homebrew/bin/g++"]
            } else {
                &["g++", "clang++"]
            };

            for &cand in candidates {
                let mut cmd = Command::new(cand);
                cmd.arg("--version");
                #[cfg(windows)]
                cmd.creation_flags(CREATE_NO_WINDOW);
                if let Ok(output) = cmd.output() {
                    if output.status.success() {
                        return Some(PathBuf::from(cand));
                    }
                }
            }
            None
        })
        .clone()
}

/// Deterministic 64-bit FNV-1a hash formatted as 16 lowercase hex chars.
/// Includes `ABI_VERSION`, `ESIM_ABI_H`, and the board's shim header so ABI or shim changes
/// automatically invalidate stale cached DLLs.
pub fn content_hash_hex(board: &str, source_code: &str) -> String {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    let mut h = FNV_OFFSET;
    let update = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= b as u64;
            *h = h.wrapping_mul(FNV_PRIME);
        }
        *h ^= 0u64;
        *h = h.wrapping_mul(FNV_PRIME);
    };
    let norm_board = board.trim().to_ascii_lowercase();
    let shim = if norm_board.starts_with("stm32") {
        STM32_HAL_SHIM_H
    } else {
        ARDUINO_SHIM_H
    };
    update(&mut h, &ABI_VERSION.to_le_bytes());
    update(&mut h, ESIM_ABI_H.as_bytes());
    update(&mut h, shim.as_bytes());
    update(&mut h, norm_board.as_bytes());
    update(&mut h, source_code.as_bytes());
    format!("{:016x}", h)
}

fn shared_lib_ext() -> &'static str {
    if cfg!(windows) {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    }
}

/// Compile Arduino or STM32 C/C++ firmware into a shared library in `cache_dir`.
/// Uses content hash caching so unchanged firmware is never recompiled.
pub fn compile_firmware(
    mcu_id: &str,
    board: &str,
    source_code: &str,
    cache_dir: &Path,
) -> Result<CompiledFirmware, Vec<LintDiagnostic>> {
    let norm_board = board.trim().to_ascii_lowercase();
    let is_stm32 = norm_board.starts_with("stm32");
    let is_arduino = norm_board.starts_with("arduino");
    if !is_arduino && !is_stm32 {
        return Err(vec![LintDiagnostic {
            code: "MCU_UNSUPPORTED_BOARD".to_string(),
            severity: "error".to_string(),
            message: format!(
                "MCU '{}' specifies unsupported board '{}'. Supported: arduino_uno, stm32f103.",
                mcu_id, board
            ),
            target_type: "mcu".to_string(),
            target_id: Some(mcu_id.to_string()),
            node: None,
            line: None,
        }]);
    }

    fs::create_dir_all(cache_dir).map_err(|e| {
        vec![LintDiagnostic {
            code: "MCU_COMPILE_ERROR".to_string(),
            severity: "error".to_string(),
            message: format!("Failed to create MCU cache dir: {}", e),
            target_type: "mcu".to_string(),
            target_id: Some(mcu_id.to_string()),
            node: None,
            line: None,
        }]
    })?;

    let hash = content_hash_hex(&norm_board, source_code);
    let dll_path = cache_dir.join(format!("mcu_{}.{}", hash, shared_lib_ext()));

    if dll_path.is_file() {
        return Ok(CompiledFirmware {
            dll_path,
            content_hash: hash,
            cache_hit: true,
        });
    }

    let compiler = find_cpp_compiler().ok_or_else(|| {
        vec![LintDiagnostic {
            code: "MCU_COMPILER_NOT_FOUND".to_string(),
            severity: "error".to_string(),
            message: "No C++ compiler (g++ or clang++) found in PATH or MSYS2.".to_string(),
            target_type: "mcu".to_string(),
            target_id: Some(mcu_id.to_string()),
            node: None,
            line: None,
        }]
    })?;

    // Write embedded SIL shim headers into cache_dir
    write_if_changed(&cache_dir.join("esim_abi.h"), ESIM_ABI_H)?;
    write_if_changed(&cache_dir.join("Arduino.h"), ARDUINO_SHIM_H)?;
    write_if_changed(&cache_dir.join("stm32_hal.h"), STM32_HAL_SHIM_H)?;

    // Build wrapper translation unit with `#line 1 "user_firmware.cpp"` for exact user line numbers
    let (header_include, entrypoints) = if is_stm32 {
        (
            "#include \"stm32_hal.h\"\n",
            r#"
struct EsimCtxGuard {
    explicit EsimCtxGuard(McuHostContext* ctx) { g_esim_ctx = ctx; }
    ~EsimCtxGuard() { g_esim_ctx = nullptr; }
};
extern "C" ESIM_EXPORT void esim_mcu_init(McuHostContext* ctx) {
    EsimCtxGuard guard(ctx);
    app_init();
}
extern "C" ESIM_EXPORT void esim_mcu_step(McuHostContext* ctx) {
    EsimCtxGuard guard(ctx);
    HAL_TIM_PeriodElapsedCallback(&htim1);
}
"#,
        )
    } else {
        (
            "#include \"Arduino.h\"\n",
            r#"
struct EsimCtxGuard {
    explicit EsimCtxGuard(McuHostContext* ctx) { g_esim_ctx = ctx; }
    ~EsimCtxGuard() { g_esim_ctx = nullptr; }
};
extern "C" ESIM_EXPORT void esim_mcu_init(McuHostContext* ctx) {
    EsimCtxGuard guard(ctx);
    setup();
}
extern "C" ESIM_EXPORT void esim_mcu_step(McuHostContext* ctx) {
    EsimCtxGuard guard(ctx);
    loop();
}
"#,
        )
    };

    let wrapped_src = format!(
        "{}#line 1 \"user_firmware.cpp\"\n{}\n#line 1 \"esim_entrypoints.cpp\"\n{}",
        header_include, source_code, entrypoints
    );

    let pid = std::process::id();
    let seq = COMPILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let cpp_path = cache_dir.join(format!("mcu_{}_{}_{}.cpp", hash, pid, seq));
    let tmp_dll_path =
        cache_dir.join(format!("mcu_{}_{}_{}.tmp.{}", hash, pid, seq, shared_lib_ext()));

    fs::write(&cpp_path, wrapped_src).map_err(|e| {
        vec![LintDiagnostic {
            code: "MCU_COMPILE_ERROR".to_string(),
            severity: "error".to_string(),
            message: format!("Failed to write temporary firmware source: {}", e),
            target_type: "mcu".to_string(),
            target_id: Some(mcu_id.to_string()),
            node: None,
            line: None,
        }]
    })?;

    let mut cmd = Command::new(&compiler);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.arg("-shared")
        .arg("-O2")
        .arg("-std=c++17")
        .arg("-I")
        .arg(cache_dir);

    if !cfg!(windows) {
        cmd.arg("-fPIC");
    } else {
        // Self-contained DLL on Windows (avoids missing libstdc++-6.dll / libwinpthread-1.dll at LoadLibrary time)
        cmd.arg("-static-libgcc")
            .arg("-static-libstdc++")
            .arg("-Wl,-Bstatic")
            .arg("-lwinpthread")
            .arg("-Wl,-Bdynamic");
    }

    cmd.arg(&cpp_path).arg("-o").arg(&tmp_dll_path);

    let output = cmd.output().map_err(|e| {
        let _ = fs::remove_file(&cpp_path);
        vec![LintDiagnostic {
            code: "MCU_COMPILE_ERROR".to_string(),
            severity: "error".to_string(),
            message: format!("Failed to invoke C++ compiler '{}': {}", compiler.display(), e),
            target_type: "mcu".to_string(),
            target_id: Some(mcu_id.to_string()),
            node: None,
            line: None,
        }]
    })?;

    let _ = fs::remove_file(&cpp_path);

    if !output.status.success() {
        let _ = fs::remove_file(&tmp_dll_path);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let diags = parse_compiler_errors(mcu_id, &stderr);
        return Err(diags);
    }

    // Atomically move compiled DLL into cache path (ignore error if another thread beat us)
    if !dll_path.is_file()
        && fs::rename(&tmp_dll_path, &dll_path).is_err()
        && !dll_path.is_file()
    {
        let _ = fs::copy(&tmp_dll_path, &dll_path);
    }
    let _ = fs::remove_file(&tmp_dll_path);

    Ok(CompiledFirmware {
        dll_path,
        content_hash: hash,
        cache_hit: false,
    })
}

fn write_if_changed(path: &Path, content: &str) -> Result<(), Vec<LintDiagnostic>> {
    let _guard = HEADER_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == content {
            return Ok(());
        }
    }
    let seq = COMPILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("h.tmp.{}.{}", std::process::id(), seq));
    fs::write(&tmp, content).map_err(|e| {
        vec![LintDiagnostic {
            code: "MCU_COMPILE_ERROR".to_string(),
            severity: "error".to_string(),
            message: format!("Failed to write header '{}': {}", path.display(), e),
            target_type: "global".to_string(),
            target_id: None,
            node: None,
            line: None,
        }]
    })?;
    if fs::rename(&tmp, path).is_err() {
        // Fallback if target was concurrently created or locked on Windows
        if fs::read_to_string(path).ok().as_deref() != Some(content) {
            fs::write(path, content).map_err(|e| {
                let _ = fs::remove_file(&tmp);
                vec![LintDiagnostic {
                    code: "MCU_COMPILE_ERROR".to_string(),
                    severity: "error".to_string(),
                    message: format!("Failed to write header '{}': {}", path.display(), e),
                    target_type: "global".to_string(),
                    target_id: None,
                    node: None,
                    line: None,
                }]
            })?;
        }
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

/// Parse GCC/Clang stderr into structured `LintDiagnostic`s with exact user line numbers.
pub fn parse_compiler_errors(mcu_id: &str, stderr: &str) -> Vec<LintDiagnostic> {
    let mut diags = Vec::new();

    for raw_line in stderr.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("user_firmware.cpp:") {
            let parts: Vec<&str> = rest.splitn(4, ':').collect();
            if parts.len() >= 3 {
                if let Ok(line_num) = parts[0].trim().parse::<u32>() {
                    // Format: `<line>:<col>: error: <msg>` or `<line>: error: <msg>`
                    let (severity_part, msg_part): (&str, String) = if parts.len() == 4
                        && parts[1].trim().parse::<u32>().is_ok()
                    {
                        (parts[2].trim(), parts[3].trim().to_string())
                    } else {
                        (parts[1].trim(), parts[2..].join(":").trim().to_string())
                    };

                    if severity_part.contains("error") {
                        diags.push(LintDiagnostic {
                            code: "MCU_COMPILE_ERROR".to_string(),
                            severity: "error".to_string(),
                            message: msg_part,
                            target_type: "mcu".to_string(),
                            target_id: Some(mcu_id.to_string()),
                            node: None,
                            line: Some(line_num),
                        });
                    }
                }
            }
        }
    }

    if diags.is_empty() {
        let summary = stderr
            .lines()
            .filter(|l| l.contains("error:") || l.contains("undefined reference"))
            .take(4)
            .collect::<Vec<_>>()
            .join(" | ");
        let msg = if summary.is_empty() {
            stderr.trim().chars().take(400).collect::<String>()
        } else {
            summary
        };
        diags.push(LintDiagnostic {
            code: "MCU_COMPILE_ERROR".to_string(),
            severity: "error".to_string(),
            message: msg,
            target_type: "mcu".to_string(),
            target_id: Some(mcu_id.to_string()),
            node: None,
            line: None,
        });
    }

    diags
}
