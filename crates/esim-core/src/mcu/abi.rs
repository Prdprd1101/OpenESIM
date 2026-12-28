//! C ABI Host Context and Embedded Arduino / STM32 HAL SIL Shim Headers (Phase 3).

use std::ffi::{c_char, c_void};

/// Incremented whenever `McuHostContext` layout or shim ABI changes.
/// Included in the firmware DLL content hash to prevent loading stale ABI DLLs.
pub const ABI_VERSION: u32 = 4;

pub type McuLogCallback = extern "C" fn(*mut c_void, *const c_char, *const c_char);
pub type McuInitFn = unsafe extern "C" fn(*mut McuHostContext);
pub type McuStepFn = unsafe extern "C" fn(*mut McuHostContext);

/// C-compatible shared context passed between Rust Host and compiled C/C++ Firmware DLL.
#[repr(C)]
pub struct McuHostContext {
    pub time_us: u64,
    pub dt_us: f64,
    pub vref: f64,
    pub adc_volts: [f64; 32],
    pub gpio_in: [u8; 64],
    pub gpio_out: [u8; 64],
    pub gpio_dir: [u8; 64],
    pub pwm_duty: [f64; 32],
    pub pwm_freq: [f64; 32],
    pub pwm_active: [u8; 32],
    pub user_data: *mut c_void,
    pub log_cb: Option<McuLogCallback>,
}

impl McuHostContext {
    pub fn new(vref: f64, user_data: *mut c_void, log_cb: McuLogCallback) -> Self {
        Self {
            time_us: 0,
            dt_us: 50.0,
            vref,
            adc_volts: [0.0; 32],
            gpio_in: [0; 64],
            gpio_out: [0; 64],
            gpio_dir: [0; 64],
            pwm_duty: [0.0; 32],
            pwm_freq: [20_000.0; 32],
            pwm_active: [0; 32],
            user_data,
            log_cb: Some(log_cb),
        }
    }
}

/// Shared C++ header defining `McuHostContext` identically to Rust `#[repr(C)]`.
pub const ESIM_ABI_H: &str = r#"#pragma once
#include <cstdint>
#include <cstddef>
#include <cstdio>
#include <cstring>
#include <cmath>
#include <string>
#include <sstream>
#include <iomanip>

#ifdef _WIN32
  #define ESIM_EXPORT __declspec(dllexport)
#else
  #define ESIM_EXPORT __attribute__((visibility("default")))
#endif

typedef void (*EsimLogCb)(void* user_data, const char* bus, const char* text);

struct McuHostContext {
    uint64_t time_us;
    double dt_us;
    double vref;
    double adc_volts[32];
    uint8_t gpio_in[64];
    uint8_t gpio_out[64];
    uint8_t gpio_dir[64];
    double pwm_duty[32];
    double pwm_freq[32];
    uint8_t pwm_active[32];
    void* user_data;
    EsimLogCb log_cb;
};

#if defined(__MINGW32__)
// MinGW-w64 POSIX-threads `thread_local` lowers to `emutls`, which can AB-BA deadlock
// with Windows `DLL_THREAD_DETACH` loader lock when multiple MCU DLLs run across threads.
// Each `McuRuntime` already loads an isolated per-instance DLL copy and accesses it via `&mut self`.
static McuHostContext* g_esim_ctx = nullptr;
#else
thread_local McuHostContext* g_esim_ctx = nullptr;
#endif

inline void esim_log_bus(const char* bus, const char* text) {
    if (g_esim_ctx && g_esim_ctx->log_cb && text) {
        g_esim_ctx->log_cb(g_esim_ctx->user_data, bus, text);
    }
}

// Phase 3 scope: SPI / I2C / CAN hooks are TX-only Bus Monitor loggers.
// `esim_spi_transfer` logs transmitted bytes and returns 0 (no RX bus broker yet).
inline uint8_t esim_spi_transfer(uint8_t tx) {
    char buf[48];
    std::snprintf(buf, sizeof(buf), "TX:0x%02X", (unsigned)tx);
    esim_log_bus("SPI", buf);
    return 0;
}

inline void esim_i2c_write(uint8_t addr, const uint8_t* data, size_t len) {
    if (!data || len == 0) return;
    std::ostringstream oss;
    oss << "ADDR:0x" << std::hex << std::uppercase << std::setw(2) << std::setfill('0') << (unsigned)addr << " DATA:";
    for (size_t i = 0; i < len; ++i) {
        if (i > 0) oss << ' ';
        oss << std::setw(2) << std::setfill('0') << (unsigned)data[i];
    }
    std::string s = oss.str();
    esim_log_bus("I2C", s.c_str());
}

inline void esim_can_send(uint32_t id, const uint8_t* data, uint8_t len) {
    if (!data || len == 0) return;
    std::ostringstream oss;
    oss << "ID:0x" << std::hex << std::uppercase << id << " DLC:" << std::dec << (unsigned)len << " DATA:";
    for (uint8_t i = 0; i < len; ++i) {
        if (i > 0) oss << ' ';
        oss << std::hex << std::uppercase << std::setw(2) << std::setfill('0') << (unsigned)data[i];
    }
    std::string s = oss.str();
    esim_log_bus("CAN", s.c_str());
}
"#;

/// Embedded Arduino SIL Shim Header (`Arduino.h`).
pub const ARDUINO_SHIM_H: &str = r#"#pragma once
#include "esim_abi.h"

#define HIGH 1
#define LOW 0
#define INPUT 0
#define OUTPUT 1
#define INPUT_PULLUP 2

#define A0 0
#define A1 1
#define A2 2
#define A3 3
#define A4 4
#define A5 5
#define A6 6
#define A7 7
#define LED_BUILTIN 13

template <typename T>
inline T constrain(T x, T a, T b) {
    return (x < a) ? a : ((x > b) ? b : x);
}

inline long map(long x, long in_min, long in_max, long out_min, long out_max) {
    if (in_max == in_min) return out_min;
    return (x - in_min) * (out_max - out_min) / (in_max - in_min) + out_min;
}

inline uint64_t micros() {
    return g_esim_ctx ? g_esim_ctx->time_us : 0ULL;
}

inline uint64_t millis() {
    return g_esim_ctx ? (g_esim_ctx->time_us / 1000ULL) : 0ULL;
}

inline void delay(unsigned long) {}
inline void delayMicroseconds(unsigned int) {}

inline void pinMode(int pin, int mode) {
    if (!g_esim_ctx || pin < 0 || pin >= 64) return;
    g_esim_ctx->gpio_dir[pin] = (mode == OUTPUT) ? 1 : 0;
}

inline void digitalWrite(int pin, int val) {
    if (!g_esim_ctx || pin < 0 || pin >= 64) return;
    g_esim_ctx->gpio_dir[pin] = 1;
    g_esim_ctx->gpio_out[pin] = (val != LOW) ? 1 : 0;
    if (pin < 32) {
        g_esim_ctx->pwm_active[pin] = 0;
    }
}

inline int digitalRead(int pin) {
    if (!g_esim_ctx || pin < 0 || pin >= 64) return LOW;
    return g_esim_ctx->gpio_in[pin] ? HIGH : LOW;
}

inline int analogRead(int channel) {
    if (!g_esim_ctx || channel < 0 || channel >= 32) return 0;
    double vref = (g_esim_ctx->vref > 1e-9) ? g_esim_ctx->vref : 5.0;
    double ratio = g_esim_ctx->adc_volts[channel] / vref;
    if (ratio < 0.0) ratio = 0.0;
    if (ratio > 1.0) ratio = 1.0;
    return static_cast<int>(std::lround(ratio * 1023.0));
}

inline void analogWrite(int pin, int value) {
    if (!g_esim_ctx || pin < 0 || pin >= 32) return;
    int clamped = constrain(value, 0, 255);
    g_esim_ctx->gpio_dir[pin] = 1;
    g_esim_ctx->pwm_active[pin] = 1;
    g_esim_ctx->pwm_duty[pin] = static_cast<double>(clamped) / 255.0;
    if (g_esim_ctx->pwm_freq[pin] <= 0.0) {
        g_esim_ctx->pwm_freq[pin] = 20000.0;
    }
}

inline void analogWriteFrequency(int pin, double freq_hz) {
    if (!g_esim_ctx || pin < 0 || pin >= 32) return;
    if (freq_hz > 0.0) {
        g_esim_ctx->pwm_freq[pin] = freq_hz;
    }
}

class EsimSerial {
public:
    void begin(unsigned long) { buf_.clear(); }

    void print(const char* s) {
        if (!s) return;
        buf_ += s;
        flush_newlines();
    }
    void print(const std::string& s) { print(s.c_str()); }
    void print(int v) { print(std::to_string(v)); }
    void print(unsigned int v) { print(std::to_string(v)); }
    void print(long v) { print(std::to_string(v)); }
    void print(unsigned long v) { print(std::to_string(v)); }
    void print(long long v) { print(std::to_string(v)); }
    void print(unsigned long long v) { print(std::to_string(v)); }
    void print(double v, int digits = 2) {
        std::ostringstream oss;
        oss << std::fixed << std::setprecision(digits) << v;
        print(oss.str());
    }
    void print(float v, int digits = 2) { print(static_cast<double>(v), digits); }

    void println() { flush_line(); }
    void println(const char* s) { print(s); flush_line(); }
    void println(const std::string& s) { print(s); flush_line(); }
    void println(int v) { print(v); flush_line(); }
    void println(unsigned int v) { print(v); flush_line(); }
    void println(long v) { print(v); flush_line(); }
    void println(unsigned long v) { print(v); flush_line(); }
    void println(long long v) { print(v); flush_line(); }
    void println(unsigned long long v) { print(v); flush_line(); }
    void println(double v, int digits = 2) { print(v, digits); flush_line(); }
    void println(float v, int digits = 2) { print(v, digits); flush_line(); }

private:
    std::string buf_;

    void flush_newlines() {
        size_t pos;
        while ((pos = buf_.find('\n')) != std::string::npos) {
            std::string line = buf_.substr(0, pos);
            if (!line.empty() && line.back() == '\r') line.pop_back();
            esim_log_bus("UART", line.c_str());
            buf_.erase(0, pos + 1);
        }
    }

    void flush_line() {
        if (!buf_.empty() && buf_.back() == '\r') buf_.pop_back();
        esim_log_bus("UART", buf_.c_str());
        buf_.clear();
    }
};

static EsimSerial Serial;

void setup();
void loop();
"#;

/// Embedded STM32 HAL SIL Shim Header (`stm32_hal.h`).
pub const STM32_HAL_SHIM_H: &str = r#"#pragma once
#include "esim_abi.h"

typedef enum {
    GPIO_PIN_RESET = 0,
    GPIO_PIN_SET = 1
} GPIO_PinState;

struct GPIO_TypeDef {
    int port_offset;
};

static GPIO_TypeDef GPIOA_INST = { 0 };
static GPIO_TypeDef GPIOB_INST = { 16 };
static GPIO_TypeDef GPIOC_INST = { 32 };

#define GPIOA (&GPIOA_INST)
#define GPIOB (&GPIOB_INST)
#define GPIOC (&GPIOC_INST)

#define GPIO_PIN_0  0
#define GPIO_PIN_1  1
#define GPIO_PIN_2  2
#define GPIO_PIN_3  3
#define GPIO_PIN_4  4
#define GPIO_PIN_5  5
#define GPIO_PIN_6  6
#define GPIO_PIN_7  7
#define GPIO_PIN_8  8
#define GPIO_PIN_9  9
#define GPIO_PIN_10 10
#define GPIO_PIN_11 11
#define GPIO_PIN_12 12
#define GPIO_PIN_13 13
#define GPIO_PIN_14 14
#define GPIO_PIN_15 15

#define TIM_CHANNEL_1 0
#define TIM_CHANNEL_2 1
#define TIM_CHANNEL_3 2
#define TIM_CHANNEL_4 3

struct ADC_HandleTypeDef {
    int channel;
};

struct TIM_Base_InitTypeDef {
    uint32_t Period;
    double FrequencyHz;
};

struct TIM_HandleTypeDef {
    TIM_Base_InitTypeDef Init;
    int channel_pins[4];
};

struct UART_HandleTypeDef {
    int instance;
};

static ADC_HandleTypeDef hadc1 = { 0 };
static TIM_HandleTypeDef htim1 = { { 1000, 20000.0 }, { 8, 9, 10, 11 } };
static UART_HandleTypeDef huart1 = { 1 };

inline uint32_t HAL_GetTick() {
    return g_esim_ctx ? static_cast<uint32_t>(g_esim_ctx->time_us / 1000ULL) : 0U;
}

inline void HAL_GPIO_WritePin(GPIO_TypeDef* port, uint16_t pin, GPIO_PinState state) {
    if (!g_esim_ctx || !port) return;
    int idx = port->port_offset + static_cast<int>(pin);
    if (idx < 0 || idx >= 64) return;
    g_esim_ctx->gpio_dir[idx] = 1;
    g_esim_ctx->gpio_out[idx] = (state == GPIO_PIN_SET) ? 1 : 0;
    if (idx < 32) {
        g_esim_ctx->pwm_active[idx] = 0;
    }
}

inline GPIO_PinState HAL_GPIO_ReadPin(GPIO_TypeDef* port, uint16_t pin) {
    if (!g_esim_ctx || !port) return GPIO_PIN_RESET;
    int idx = port->port_offset + static_cast<int>(pin);
    if (idx < 0 || idx >= 64) return GPIO_PIN_RESET;
    return g_esim_ctx->gpio_in[idx] ? GPIO_PIN_SET : GPIO_PIN_RESET;
}

inline uint32_t HAL_ADC_GetValue(ADC_HandleTypeDef* hadc) {
    if (!g_esim_ctx || !hadc) return 0U;
    int ch = hadc->channel;
    if (ch < 0 || ch >= 32) return 0U;
    double vref = (g_esim_ctx->vref > 1e-9) ? g_esim_ctx->vref : 3.3;
    double ratio = g_esim_ctx->adc_volts[ch] / vref;
    if (ratio < 0.0) ratio = 0.0;
    if (ratio > 1.0) ratio = 1.0;
    return static_cast<uint32_t>(std::lround(ratio * 4095.0));
}

inline void __HAL_TIM_SET_COMPARE(TIM_HandleTypeDef* htim, int channel, uint32_t compare) {
    if (!g_esim_ctx || !htim || channel < 0 || channel >= 4) return;
    int pin = htim->channel_pins[channel];
    if (pin < 0 || pin >= 32) return;
    double period = (htim->Init.Period > 0) ? static_cast<double>(htim->Init.Period) : 1000.0;
    double duty = static_cast<double>(compare) / period;
    if (duty < 0.0) duty = 0.0;
    if (duty > 1.0) duty = 1.0;
    g_esim_ctx->gpio_dir[pin] = 1;
    g_esim_ctx->pwm_active[pin] = 1;
    g_esim_ctx->pwm_duty[pin] = duty;
    g_esim_ctx->pwm_freq[pin] = (htim->Init.FrequencyHz > 0.0) ? htim->Init.FrequencyHz : 20000.0;
}

inline int HAL_UART_Transmit(UART_HandleTypeDef*, const uint8_t* data, uint16_t size, uint32_t) {
    if (!data || size == 0) return 0;
    std::string msg(reinterpret_cast<const char*>(data), static_cast<size_t>(size));
    while (!msg.empty() && (msg.back() == '\n' || msg.back() == '\r')) {
        msg.pop_back();
    }
    esim_log_bus("UART", msg.c_str());
    return 0;
}

void app_init(void);
void HAL_TIM_PeriodElapsedCallback(TIM_HandleTypeDef* htim);
"#;
