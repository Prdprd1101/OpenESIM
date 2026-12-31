// OpenESIM Example Firmware: Arduino Uno Closed-Loop Buck PID Controller (24V -> 12V)
// Connected pins in examples/buck_mcu_arduino.esim.json:
//   A0 -> vout  (scaled 0..24V full-scale ADC via mcu1.vref = 24.0)
//   D9 -> gate1 (20 kHz PWM output driving MOSFET S1)

#include <Arduino.h>

static const double V_REF = 12.0;
static const double V_ADC_FULL_SCALE = 24.0;
static const double KP = 0.020;
static const double KI = 22.0;
static const double KD = 0.00001;
static const double DT = 1.0 / 20000.0;

static double integral_term = 0.0;
static double prev_err = 0.0;
static unsigned long tick_count = 0;

void setup() {
    pinMode(9, OUTPUT);
    analogWriteFrequency(9, 20000.0);
    Serial.begin(115200);
    Serial.println("OpenESIM Buck PID Ready (Vref=12.0V, f_sw=20kHz)");
}

void loop() {
    int raw_adc = analogRead(A0);
    double vout = (static_cast<double>(raw_adc) / 1023.0) * V_ADC_FULL_SCALE;
    double err = V_REF - vout;

    double p_term = KP * err;
    double d_term = KD * (err - prev_err) / DT;
    double cand_i = integral_term + KI * err * DT;
    double duty = p_term + cand_i + d_term;

    // Anti-windup clamp to [0.05, 0.95]
    if (duty > 0.95) {
        if (err < 0.0) integral_term = cand_i;
        duty = 0.95;
    } else if (duty < 0.05) {
        if (err > 0.0) integral_term = cand_i;
        duty = 0.05;
    } else {
        integral_term = cand_i;
    }
    prev_err = err;

    int pwm_8bit = static_cast<int>(duty * 255.0 + 0.5);
    analogWrite(9, constrain(pwm_8bit, 0, 255));

    // Log status over UART every 4 ms (80 ticks at 20 kHz)
    if (tick_count % 80 == 0) {
        Serial.print("t=");
        Serial.print(millis());
        Serial.print("ms Vout=");
        Serial.print(vout, 2);
        Serial.print("V Duty=");
        Serial.println(duty, 3);
    }
    tick_count++;
}
