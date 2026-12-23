//! MCU C/C++ Software-in-the-Loop (SIL) Runtime (Phase 3).

pub mod abi;
pub mod comm;
pub mod compiler;

use crate::components::sources::PwmGate;
use crate::linter::LintDiagnostic;
use crate::mcu::abi::{McuHostContext, McuInitFn, McuStepFn};
use crate::mcu::comm::{CommLogCollector, SerialLogEntry};
use crate::mcu::compiler::compile_firmware;
use crate::schema::McuBlock;
use libloading::Library;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_char, c_void, CStr};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

static INSTANCE_COUNTER: AtomicU64 = AtomicU64::new(1);
/// Serializes OS DLL load/unload (`LoadLibrary` / `FreeLibrary`) across threads to avoid
/// MinGW-w64 / Windows loader-lock deadlocks when multiple MCUs run in parallel.
static DLL_LIFECYCLE_LOCK: Mutex<()> = Mutex::new(());

/// Hardware-style Timer Compare Shadow Register wrapper around `PwmGate`.
/// Buffers duty/frequency updates (`next_duty`, `next_freq`) and latches them only at
/// PWM period boundaries when `tick_hz > pwm_freq` to prevent mid-cycle glitches/double-pulsing.
struct ShadowPwmGate {
    active: PwmGate,
    next_duty: f64,
    next_freq: f64,
    last_cycle: Option<i64>,
}

impl ShadowPwmGate {
    fn new(freq: f64, duty: f64) -> Self {
        Self {
            active: PwmGate::new(freq, duty, 0.0),
            next_duty: duty.clamp(0.0, 1.0),
            next_freq: freq,
            last_cycle: None,
        }
    }

    #[inline]
    fn cycle_eps(period: f64) -> f64 {
        // Match `tick_if_due()` tolerance (1e-12 s) so floating-point jitter does not defer
        // duty/frequency latching by an entire PWM period.
        1e-12_f64.max(1e-12 * period)
    }

    #[inline]
    fn cycle_index(freq: f64, phase_sec: f64, time: f64) -> i64 {
        let period = (1.0 / freq.max(1e-9)).max(1e-12);
        let eps = Self::cycle_eps(period);
        ((time + phase_sec + eps) / period).floor() as i64
    }

    fn latch(&mut self, time: f64) {
        let freq_changed = (self.next_freq - self.active.freq).abs() > 1e-12;
        self.active.freq = self.next_freq;
        self.active.duty = self.next_duty;
        if self.active.freq > 0.0 {
            let new_period = (1.0 / self.active.freq).max(1e-12);
            if freq_changed {
                // Re-anchor phase so `(time + phase_sec).rem_euclid(new_period) == 0`,
                // preventing mid-cycle phase jumps when switching frequencies.
                let rem = time.rem_euclid(new_period);
                let eps = Self::cycle_eps(new_period);
                self.active.phase_sec = if rem <= eps || (new_period - rem) <= eps {
                    0.0
                } else {
                    new_period - rem
                };
            }
            self.last_cycle = Some(Self::cycle_index(
                self.active.freq,
                self.active.phase_sec,
                time,
            ));
        } else {
            self.active.phase_sec = 0.0;
            self.last_cycle = None;
        }
    }

    fn stage(&mut self, freq: f64, duty: f64, time: f64) {
        self.next_freq = freq;
        self.next_duty = duty.clamp(0.0, 1.0);
        // Latch immediately at t = 0 or if no period is running yet
        if self.last_cycle.is_none() || self.active.freq <= 0.0 || time <= 1e-12 {
            self.latch(time);
            return;
        }
        let cycle = Self::cycle_index(self.active.freq, self.active.phase_sec, time);
        if Some(cycle) != self.last_cycle {
            self.latch(time);
        }
    }

    fn sync_boundary(&mut self, time: f64) {
        if self.active.freq <= 0.0 {
            return;
        }
        let cycle = Self::cycle_index(self.active.freq, self.active.phase_sec, time);
        if Some(cycle) != self.last_cycle {
            self.latch(time);
        }
    }
}

#[derive(Debug, Clone)]
struct ParsedPin {
    pin_name: String,
    kind: McuPinKind,
    net_name: String,
    /// Precomputed ADC channel index for `A0..A31` and dual-purpose STM32 `PA0..PA7`.
    adc_channel: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McuPinKind {
    Analog(usize),
    Digital(usize),
}

/// Parse Arduino (`A0..A31`, `D0..D63`, `0..63`) or STM32 (`PA0..PA15`, `PB0..PB15`, `PC0..PC15`) pin names.
pub fn parse_pin_name(pin: &str) -> Option<McuPinKind> {
    let s = pin.trim().to_ascii_uppercase();
    if let Some(rest) = s.strip_prefix("PA") {
        let n: usize = rest.parse().ok()?;
        if n < 16 {
            return Some(McuPinKind::Digital(n));
        }
    } else if let Some(rest) = s.strip_prefix("PB") {
        let n: usize = rest.parse().ok()?;
        if n < 16 {
            return Some(McuPinKind::Digital(16 + n));
        }
    } else if let Some(rest) = s.strip_prefix("PC") {
        let n: usize = rest.parse().ok()?;
        if n < 16 {
            return Some(McuPinKind::Digital(32 + n));
        }
    } else if let Some(rest) = s.strip_prefix('A') {
        let n: usize = rest.parse().ok()?;
        if n < 32 {
            return Some(McuPinKind::Analog(n));
        }
    } else if let Some(rest) = s.strip_prefix('D') {
        let n: usize = rest.parse().ok()?;
        if n < 64 {
            return Some(McuPinKind::Digital(n));
        }
    } else if let Ok(n) = s.parse::<usize>() {
        if n < 64 {
            return Some(McuPinKind::Digital(n));
        }
    }
    None
}

extern "C" fn host_log_trampoline(user_data: *mut c_void, bus: *const c_char, text: *const c_char) {
    if user_data.is_null() || bus.is_null() || text.is_null() {
        return;
    }
    // SAFETY: `user_data` points to `Box<CommLogCollector>` owned by `McuRuntime` for the entire DLL call.
    unsafe {
        let collector = &mut *(user_data as *mut CommLogCollector);
        let bus_str = CStr::from_ptr(bus).to_string_lossy();
        let text_str = CStr::from_ptr(text).to_string_lossy();
        collector.push(&bus_str, &text_str);
    }
}

/// Live C/C++ Firmware Runtime synchronized with the MNA solver's Virtual Clock & EventQueue.
pub struct McuRuntime {
    pub id: String,
    pub board: String,
    pub pins: BTreeMap<String, String>,
    pub tick_hz: f64,
    parsed_pins: Vec<ParsedPin>,
    library: Option<Library>,
    instance_dll_path: Option<PathBuf>,
    init_fn: McuInitFn,
    step_fn: McuStepFn,
    ctx: Box<McuHostContext>,
    collector: Box<CommLogCollector>,
    next_tick_time: f64,
    pwm_gates: HashMap<usize, ShadowPwmGate>,
}

impl Drop for McuRuntime {
    fn drop(&mut self) {
        // Explicitly unload the DLL before removing the per-instance copy (required on Windows).
        {
            let _guard = DLL_LIFECYCLE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            self.library.take();
        }
        if let Some(path) = self.instance_dll_path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

impl McuRuntime {
    /// Load firmware source (from external `firmware` path or embedded `code`), compile/cache DLL,
    /// and initialize the MCU runtime.
    pub fn from_block(
        block: &McuBlock,
        base_dir: Option<&Path>,
    ) -> Result<Self, Vec<LintDiagnostic>> {
        let source = resolve_firmware_source(block, base_dir)?;
        let cache_dir = default_cache_dir();
        let compiled = compile_firmware(&block.id, &block.board, &source, &cache_dir)?;

        // Copy cached DLL to a unique per-instance filename so multiple MCUs sharing the same
        // firmware code get isolated OS loader instances and never overwrite each other's static state.
        let inst_seq = INSTANCE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let safe_id: String = block
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let ext = compiled
            .dll_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("dll");
        let inst_dll_path = cache_dir.join(format!(
            "mcu_inst_{}_{}_{}_{}.{}",
            compiled.content_hash,
            std::process::id(),
            inst_seq,
            safe_id,
            ext
        ));
        fs::copy(&compiled.dll_path, &inst_dll_path).map_err(|e| {
            vec![LintDiagnostic {
                code: "MCU_LOAD_ERROR".to_string(),
                severity: "error".to_string(),
                message: format!("Failed to isolate firmware DLL instance: {}", e),
                target_type: "mcu".to_string(),
                target_id: Some(block.id.clone()),
                node: None,
                line: None,
            }]
        })?;

        // SAFETY: `inst_dll_path` is a fresh copy of our compiled C++ wrapper exporting `esim_mcu_init` and `esim_mcu_step`.
        let (library, init_fn, step_fn) = {
            let _guard = DLL_LIFECYCLE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let library = unsafe { Library::new(&inst_dll_path) }.map_err(|e| {
                let _ = fs::remove_file(&inst_dll_path);
                vec![LintDiagnostic {
                    code: "MCU_LOAD_ERROR".to_string(),
                    severity: "error".to_string(),
                    message: format!("Failed to load compiled firmware DLL: {}", e),
                    target_type: "mcu".to_string(),
                    target_id: Some(block.id.clone()),
                    node: None,
                    line: None,
                }]
            })?;

            let symbols_res: Result<(McuInitFn, McuStepFn), Vec<LintDiagnostic>> = unsafe {
                library
                    .get::<McuInitFn>(b"esim_mcu_init")
                    .map_err(|e| {
                        vec![LintDiagnostic {
                            code: "MCU_LOAD_ERROR".to_string(),
                            severity: "error".to_string(),
                            message: format!("Missing symbol esim_mcu_init: {}", e),
                            target_type: "mcu".to_string(),
                            target_id: Some(block.id.clone()),
                            node: None,
                            line: None,
                        }]
                    })
                    .and_then(|init_sym| {
                        library
                            .get::<McuStepFn>(b"esim_mcu_step")
                            .map(|step_sym| (*init_sym, *step_sym))
                            .map_err(|e| {
                                vec![LintDiagnostic {
                                    code: "MCU_LOAD_ERROR".to_string(),
                                    severity: "error".to_string(),
                                    message: format!("Missing symbol esim_mcu_step: {}", e),
                                    target_type: "mcu".to_string(),
                                    target_id: Some(block.id.clone()),
                                    node: None,
                                    line: None,
                                }]
                            })
                    })
            };
            match symbols_res {
                Ok((init_fn, step_fn)) => (library, init_fn, step_fn),
                Err(diags) => {
                    // Explicitly unload the DLL before removing the temp copy (required on Windows).
                    drop(library);
                    let _ = fs::remove_file(&inst_dll_path);
                    return Err(diags);
                }
            }
        };

        let default_vref = if block.board.to_ascii_lowercase().starts_with("stm32") {
            3.3
        } else {
            5.0
        };
        let vref = block.vref.unwrap_or(default_vref);
        let tick_hz = block.tick_hz.unwrap_or(20_000.0).max(1.0);

        let mut collector = Box::new(CommLogCollector::new(block.id.clone()));
        let user_data_ptr: *mut c_void = (&mut *collector as *mut CommLogCollector).cast();
        let ctx = Box::new(McuHostContext::new(vref, user_data_ptr, host_log_trampoline));

        let mut parsed_pins = Vec::with_capacity(block.pins.len());
        for (pin_name, net_name) in &block.pins {
            if let Some(kind) = parse_pin_name(pin_name) {
                let adc_channel = match kind {
                    McuPinKind::Analog(ch) if ch < 32 => Some(ch),
                    McuPinKind::Digital(_) => {
                        let upper = pin_name.trim().to_ascii_uppercase();
                        upper
                            .strip_prefix("PA")
                            .and_then(|rest| rest.parse::<usize>().ok())
                            .filter(|&ch| ch < 8)
                    }
                    _ => None,
                };
                parsed_pins.push(ParsedPin {
                    pin_name: pin_name.clone(),
                    kind,
                    net_name: net_name.clone(),
                    adc_channel,
                });
            }
        }

        let mut runtime = Self {
            id: block.id.clone(),
            board: block.board.clone(),
            pins: block.pins.clone(),
            tick_hz,
            parsed_pins,
            library: Some(library),
            instance_dll_path: Some(inst_dll_path),
            init_fn,
            step_fn,
            ctx,
            collector,
            next_tick_time: 0.0,
            pwm_gates: HashMap::new(),
        };

        // Call `setup()` / `app_init()` at t = 0
        runtime.collector.current_time_sec = 0.0;
        runtime.ctx.time_us = 0;
        runtime.ctx.dt_us = 1e6 / tick_hz;
        unsafe {
            (runtime.init_fn)(&mut *runtime.ctx);
        }
        runtime.refresh_pwm_gates(0.0);

        Ok(runtime)
    }

    /// Return all signal names this MCU can drive (both mapped net names and `<mcu_id>.<pin>`).
    /// Dual-purpose STM32 `PA0..PA7` pins are excluded when used as ADC inputs (not configured as outputs).
    pub fn output_signal_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for p in &self.parsed_pins {
            if let McuPinKind::Digital(pin) = p.kind {
                let is_configured_output = (pin < 64 && self.ctx.gpio_dir[pin] != 0)
                    || (pin < 32 && self.ctx.pwm_active[pin] != 0);
                if p.adc_channel.is_some() && !is_configured_output {
                    continue;
                }
                names.push(p.net_name.clone());
                names.push(format!("{}.{}", self.id, p.pin_name));
            }
        }
        names
    }

    /// Step the MCU if `time` has reached `next_tick_time`, reading ADC/GPIO inputs from `signals`.
    pub fn tick_if_due(&mut self, time: f64, signals: &HashMap<String, f64>) {
        let eps = 1e-12;
        if time + eps < self.next_tick_time {
            return;
        }

        // Update analog & digital inputs from electrical circuit signals using precomputed `adc_channel`.
        let thresh = self.ctx.vref * 0.5;
        for p in &self.parsed_pins {
            let v = signals.get(&p.net_name).copied().unwrap_or(0.0);
            if let McuPinKind::Digital(pin) = p.kind {
                if pin < 64 && self.ctx.gpio_dir[pin] == 0 {
                    self.ctx.gpio_in[pin] = if v >= thresh { 1 } else { 0 };
                }
            }
            if let Some(ch) = p.adc_channel {
                self.ctx.adc_volts[ch] = v;
            }
        }

        self.collector.current_time_sec = time;
        self.ctx.time_us = (time * 1e6).round().max(0.0) as u64;
        self.ctx.dt_us = 1e6 / self.tick_hz;

        unsafe {
            (self.step_fn)(&mut *self.ctx);
        }

        self.refresh_pwm_gates(time);

        let period = 1.0 / self.tick_hz;
        while self.next_tick_time <= time + eps {
            self.next_tick_time += period;
        }
    }

    /// Evaluate current PWM/GPIO output pin states at `time` and write into `signals`.
    pub fn evaluate_outputs(&mut self, time: f64, signals: &mut HashMap<String, f64>) {
        for p in &self.parsed_pins {
            if let McuPinKind::Digital(pin) = p.kind {
                if pin < 32 && self.ctx.pwm_active[pin] != 0 {
                    let high = self
                        .pwm_gates
                        .get_mut(&pin)
                        .map(|g| {
                            g.sync_boundary(time);
                            g.active.is_high(time)
                        })
                        .unwrap_or(false);
                    let val = if high { 1.0 } else { 0.0 };
                    signals.insert(p.net_name.clone(), val);
                    signals.insert(format!("{}.{}", self.id, p.pin_name), val);
                } else if pin < 64 && self.ctx.gpio_dir[pin] != 0 {
                    let val = if self.ctx.gpio_out[pin] != 0 {
                        1.0
                    } else {
                        0.0
                    };
                    signals.insert(p.net_name.clone(), val);
                    signals.insert(format!("{}.{}", self.id, p.pin_name), val);
                }
            }
        }
    }

    /// Next discrete event time: earliest of MCU virtual clock tick and hardware PWM edges.
    pub fn next_event_time(&self, current_time: f64) -> Option<f64> {
        let mut best: Option<f64> = if self.next_tick_time > current_time + 1e-12 {
            Some(self.next_tick_time)
        } else {
            None
        };

        for gate in self.pwm_gates.values() {
            if let Some(ev_t) = gate.active.next_event_time(current_time) {
                best = match best {
                    Some(b) if b <= ev_t => Some(b),
                    _ => Some(ev_t),
                };
            }
        }
        best
    }

    /// Maximum active PWM switching frequency driven by this MCU (for linter / diagnostics).
    pub fn max_pwm_freq(&self) -> f64 {
        self.pwm_gates
            .values()
            .map(|g| g.active.freq)
            .fold(0.0_f64, f64::max)
    }

    pub fn take_serial_logs(&mut self) -> Vec<SerialLogEntry> {
        std::mem::take(&mut self.collector.entries)
    }

    fn refresh_pwm_gates(&mut self, time: f64) {
        self.pwm_gates
            .retain(|&pin, _| pin < 32 && self.ctx.pwm_active[pin] != 0);
        for pin in 0..32 {
            if self.ctx.pwm_active[pin] != 0 {
                let freq = if self.ctx.pwm_freq[pin] > 0.0 {
                    self.ctx.pwm_freq[pin]
                } else {
                    20_000.0
                };
                let duty = self.ctx.pwm_duty[pin].clamp(0.0, 1.0);
                if let Some(shadow) = self.pwm_gates.get_mut(&pin) {
                    shadow.stage(freq, duty, time);
                } else {
                    let mut shadow = ShadowPwmGate::new(freq, duty);
                    shadow.stage(freq, duty, time);
                    self.pwm_gates.insert(pin, shadow);
                }
            }
        }
    }
}

pub fn default_cache_dir() -> PathBuf {
    std::env::temp_dir().join("openesim_mcu_cache")
}

/// Resolve firmware source code from either external `firmware` file (relative to `base_dir`)
/// or embedded `code` string.
pub fn resolve_firmware_source(
    block: &McuBlock,
    base_dir: Option<&Path>,
) -> Result<String, Vec<LintDiagnostic>> {
    if let Some(fw_path) = block
        .firmware
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let p = Path::new(fw_path);
        let resolved = if p.is_absolute() {
            p.to_path_buf()
        } else if let Some(dir) = base_dir {
            dir.join(p)
        } else {
            p.to_path_buf()
        };

        return fs::read_to_string(&resolved).map_err(|e| {
            vec![LintDiagnostic {
                code: "MCU_FIRMWARE_NOT_FOUND".to_string(),
                severity: "error".to_string(),
                message: format!(
                    "MCU '{}' could not read firmware file '{}': {}",
                    block.id,
                    resolved.display(),
                    e
                ),
                target_type: "mcu".to_string(),
                target_id: Some(block.id.clone()),
                node: None,
                line: None,
            }]
        });
    }

    if let Some(code) = block
        .code
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        return Ok(code.to_string());
    }

    Err(vec![LintDiagnostic {
        code: "MCU_NO_FIRMWARE".to_string(),
        severity: "error".to_string(),
        message: format!(
            "MCU '{}' has neither 'firmware' path nor embedded 'code'.",
            block.id
        ),
        target_type: "mcu".to_string(),
        target_id: Some(block.id.clone()),
        node: None,
        line: None,
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcu_compile_error_reports_line_number() {
        // Intentional syntax error on line 4 of user firmware
        let bad_cpp = "\
void setup() {
    pinMode(9, OUTPUT);
}
void loop() {
    int x = undeclared_identifier_xyz;
    analogWrite(9, x);
}
";
        let res = compile_firmware("mcu1", "arduino_uno", bad_cpp, &default_cache_dir());
        let diags = res.expect_err("Expected C++ compilation failure");
        let err = diags
            .iter()
            .find(|d| d.code == "MCU_COMPILE_ERROR")
            .expect("Expected MCU_COMPILE_ERROR diagnostic");
        assert_eq!(err.target_type, "mcu");
        assert_eq!(err.target_id.as_deref(), Some("mcu1"));
        assert_eq!(
            err.line,
            Some(5),
            "Expected exact line 5 for undeclared identifier, got {:?}",
            err
        );
    }

    #[test]
    fn test_mcu_stm32_hal_pwm_and_uart() {
        let stm32_cpp = r#"
void app_init(void) {
    htim1.Init.Period = 1000;
    htim1.Init.FrequencyHz = 20000.0;
    const char* boot = "STM32_BOOT_OK";
    HAL_UART_Transmit(&huart1, (const uint8_t*)boot, 13, 10);
}

void HAL_TIM_PeriodElapsedCallback(TIM_HandleTypeDef* htim) {
    uint32_t adc = HAL_ADC_GetValue(&hadc1);
    uint32_t ccr = (adc > 2048) ? 300 : 700;
    __HAL_TIM_SET_COMPARE(htim, TIM_CHANNEL_2, ccr);
    if (HAL_GetTick() == 1) {
        const char* msg = "TICK_1MS";
        HAL_UART_Transmit(&huart1, (const uint8_t*)msg, 8, 10);
    }
}
"#;
        let block = McuBlock {
            id: "stm1".into(),
            board: "stm32f103".into(),
            firmware: None,
            code: Some(stm32_cpp.into()),
            pins: [
                ("A0".into(), "vout".into()),
                ("PA9".into(), "gate1".into()),
            ]
            .into_iter()
            .collect(),
            tick_hz: Some(1000.0),
            vref: Some(3.3),
        };

        let mut rt = McuRuntime::from_block(&block, None).expect("STM32 firmware should compile");
        let mut sigs = HashMap::new();
        sigs.insert("vout".into(), 1.0); // < 1.65V -> adc < 2048 -> duty = 700/1000 = 0.7
        rt.tick_if_due(0.0, &sigs);
        rt.tick_if_due(0.001, &sigs);

        let logs = rt.take_serial_logs();
        assert!(logs.iter().any(|l| l.bus == "UART" && l.text == "STM32_BOOT_OK"));
        assert!(logs.iter().any(|l| l.bus == "UART" && l.text == "TICK_1MS"));
        assert!((rt.ctx.pwm_duty[9] - 0.7).abs() < 1e-6);
    }

    #[test]
    fn test_mcu_two_instances_isolated_static_state() {
        let shared_cpp = r#"
static int counter = 0;
void setup() { counter = 0; }
void loop() {
    counter += 1;
    Serial.println(counter);
}
"#;
        let mk = |id: &str| McuBlock {
            id: id.into(),
            board: "arduino_uno".into(),
            firmware: None,
            code: Some(shared_cpp.into()),
            pins: BTreeMap::new(),
            tick_hz: Some(1000.0),
            vref: Some(5.0),
        };
        let mut rt1 = McuRuntime::from_block(&mk("mcu_a"), None).expect("mcu_a compile");
        let mut rt2 = McuRuntime::from_block(&mk("mcu_b"), None).expect("mcu_b compile");
        let empty = HashMap::new();

        rt1.tick_if_due(0.0, &empty);
        rt1.tick_if_due(0.001, &empty);
        rt1.tick_if_due(0.002, &empty);
        rt2.tick_if_due(0.0, &empty);

        let logs1: Vec<_> = rt1
            .take_serial_logs()
            .into_iter()
            .map(|l| l.text)
            .collect();
        let logs2: Vec<_> = rt2
            .take_serial_logs()
            .into_iter()
            .map(|l| l.text)
            .collect();
        assert_eq!(logs1, vec!["1", "2", "3"]);
        assert_eq!(logs2, vec!["1"]);
    }

    #[test]
    fn test_mcu_stm32_pa0_adc_mapping_and_outputs() {
        let stm32_cpp = r#"
void app_init(void) {
    htim1.Init.Period = 1000;
    htim1.Init.FrequencyHz = 20000.0;
}

void HAL_TIM_PeriodElapsedCallback(TIM_HandleTypeDef* htim) {
    uint32_t adc = HAL_ADC_GetValue(&hadc1);
    uint32_t ccr = (adc > 2048) ? 250 : 750;
    __HAL_TIM_SET_COMPARE(htim, TIM_CHANNEL_2, ccr);
}
"#;
        let block = McuBlock {
            id: "stm_pa".into(),
            board: "stm32f103".into(),
            firmware: None,
            code: Some(stm32_cpp.into()),
            pins: [
                ("PA0".into(), "vout".into()),
                ("PA9".into(), "gate1".into()),
            ]
            .into_iter()
            .collect(),
            tick_hz: Some(20_000.0),
            vref: Some(3.3),
        };

        let mut rt = McuRuntime::from_block(&block, None).expect("STM32 PA0 firmware compile");
        // PA0 is dual-purpose ADC input and not configured as output -> excluded from output_signal_names
        let outs = rt.output_signal_names();
        assert!(!outs.contains(&"vout".to_string()));
        assert!(!outs.contains(&"stm_pa.PA0".to_string()));
        assert!(outs.contains(&"gate1".to_string()));

        // Low voltage on PA0 (1.0V < 1.65V) -> adc < 2048 -> duty 0.75
        let mut sigs = HashMap::new();
        sigs.insert("vout".into(), 1.0);
        rt.tick_if_due(0.0, &sigs);
        assert!((rt.ctx.adc_volts[0] - 1.0).abs() < 1e-9);
        assert!((rt.ctx.pwm_duty[9] - 0.75).abs() < 1e-6);

        // High voltage on PA0 (2.5V > 1.65V) -> adc > 2048 -> duty 0.25
        sigs.insert("vout".into(), 2.5);
        rt.tick_if_due(50e-6, &sigs);
        assert!((rt.ctx.adc_volts[0] - 2.5).abs() < 1e-9);
        assert!((rt.ctx.pwm_duty[9] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn test_shadow_pwm_gate_freq_and_duty_change_no_phase_jump() {
        // 1. tick_hz == pwm_freq (20 kHz, period 50 us) with floating-point jitter (-0.5 ps)
        let mut g = ShadowPwmGate::new(20_000.0, 0.5);
        g.stage(20_000.0, 0.5, 0.0);
        assert_eq!(g.active.phase_sec, 0.0);
        assert!((g.active.duty - 0.5).abs() < 1e-12);

        // Mid-cycle update at 25 us must stay buffered until period boundary
        g.stage(20_000.0, 0.75, 25e-6);
        assert!((g.active.duty - 0.5).abs() < 1e-12);
        assert!(g.active.is_high(10e-6));
        assert!(!g.active.is_high(30e-6));

        // Slight jitter right before 50 us boundary (-0.5 ps) must STILL latch immediately (no 1-cycle delay)
        g.stage(20_000.0, 0.75, 50e-6 - 0.5e-12);
        assert!((g.active.duty - 0.75).abs() < 1e-12);
        assert!(g.active.is_high(50e-6 + 35e-6));
        assert!(!g.active.is_high(50e-6 + 40e-6));

        // 2. Frequency change (20 kHz -> 10 kHz, period 100 us) at t = 150 us (not a multiple of 100 us)
        // Must re-anchor phase_sec so t = 150 us starts cleanly at phase 0 (no mid-cycle pulse glitch)
        let t_switch = 150e-6;
        g.stage(10_000.0, 0.3, t_switch);
        let new_period = 1.0 / 10_000.0;
        let phase_mod = (t_switch + g.active.phase_sec).rem_euclid(new_period);
        assert!(
            phase_mod < 1e-12 || (new_period - phase_mod) < 1e-12,
            "Expected phase 0 at t_switch, got phase_mod = {:.3e}",
            phase_mod
        );
        assert!((g.active.freq - 10_000.0).abs() < 1e-9);
        assert!((g.active.duty - 0.3).abs() < 1e-12);
        // Should be HIGH for [150 us, 180 us) and LOW for [180 us, 250 us)
        assert!(g.active.is_high(150e-6));
        assert!(g.active.is_high(179e-6));
        assert!(!g.active.is_high(181e-6));
        assert!(!g.active.is_high(249e-6));
        let next_ev = g.active.next_event_time(150e-6).unwrap();
        assert!(
            (next_ev - 180e-6).abs() < 1e-12,
            "Expected falling edge at 180us, got {:.9e}",
            next_ev
        );
    }

    #[test]
    fn test_shadow_pwm_gate_sync_boundary_with_jitter() {
        // Case where firmware stages a new duty at mid-cycle (t = 25 us) and sync_boundary
        // is called at t = 50 us - 0.5 ps (before next tick).
        let mut g = ShadowPwmGate::new(20_000.0, 0.25);
        g.stage(20_000.0, 0.25, 0.0);
        g.stage(20_000.0, 0.80, 25e-6);
        assert!((g.active.duty - 0.25).abs() < 1e-12);

        g.sync_boundary(50e-6 - 0.5e-12);
        assert!(
            (g.active.duty - 0.80).abs() < 1e-12,
            "sync_boundary should latch duty 0.80 at jittered boundary"
        );
        // Changing frequency to 30 kHz (non-divisor) at t = 100 us aligns phase cleanly
        g.stage(30_000.0, 0.50, 75e-6);
        assert!((g.active.freq - 20_000.0).abs() < 1e-9);
        g.sync_boundary(100e-6);
        assert!((g.active.freq - 30_000.0).abs() < 1e-9);
        let p30 = 1.0 / 30_000.0;
        let rem = (100e-6 + g.active.phase_sec).rem_euclid(p30);
        assert!(rem < 1e-12 || (p30 - rem) < 1e-12);
    }
}
