//! This module is used to define the registers on the XY PSUs.

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[repr(u16)]
pub enum XyRegister {
    /// __R/W__ - Voltage setting.
    VSet = 0x00,
    /// __R/W__ - Current setting.
    ISet = 0x01,
    /// __R__ - Output voltage display value.
    VOut = 0x02,
    /// __R__ - Output current display value.
    IOut = 0x03,
    /// __R__ - Output power display value.
    Power = 0x04,
    /// __R__ - Input voltage display value.
    UIn = 0x05,
    /// __R__ - Output Ah is low by 16 bits.
    AhLow = 0x06,
    /// __R__ - Output Ah is high by 16 bits.
    AhHigh = 0x07,
    /// __R__ - Output Wh is low by 16 bits.
    WhLow = 0x08,
    /// __R__ - Output Wh is high by 16 bits.
    WhHigh = 0x09,
    /// __R__ - Open time-length-hours.
    OutH = 0x0A,
    /// __R__ - Open time-length-minutes.
    OutM = 0x0B,
    /// __R__ - Open time-seconds.
    OutS = 0x0C,
    /// __R__ - Internal temperature value (deci-degrees, 0.1°).
    TIn = 0x0D,
    /// __R__ - External temperature value (deci-degrees, 0.1°).
    TEx = 0x0E,
    /// __R/W__ - Key lock.
    /// * `0` - Unlocked.
    /// * `1` - Locked.
    Lock = 0x0F,
    /// __R/W__ - Protect status.
    ///
    /// See [`ProtectionStatus`] for possible protection statuses.
    ///
    /// Writing a `0x00` to this register will clear any active protections. This will stop the
    /// beeping on the device.
    Protect = 0x10,
    /// __R__ - Constant voltage / constant current state.
    /// * `0` - CV.
    /// * `1` - CC.
    ///
    /// See [`ControlMode`].
    CvCc = 0x11,
    /// __R/W__ - Switched output.
    /// * `0` - "Closed state" (disabled).
    /// * `1` - "Open state" (enabled).
    OnOff = 0x12,
    /// __R/W__ - The temperature symbol.
    FC = 0x13,
    /// __R/W__ - Backlight brightness level.
    ///
    /// Range = 0-5.
    ///
    /// 0 is darkest, and 5 is the brightest.
    BLed = 0x14,
    /// __R/W__ - Rest screen time.
    Sleep = 0x15,
    /// __R__ - Product model.
    Model = 0x16,
    /// __R__ - Firmware version number.
    Version = 0x17,
    /// __R/W__ - Slave address of the machine.
    SlaveAdd = 0x18,
    /// __R/W__ - Baud rate.
    ///
    /// See [`BaudRate`] for possible options.
    BaudRateL = 0x19,
    /// __R/W__ - Internal temperature correction.
    TInOffset = 0x1A,
    /// __R/W__ - External temperature correction.
    TExOffset = 0x1B,
    /// __R/W__ - The buzzer switch.
    Buzzer = 0x1C,
    /// __R/W__ - Quickly call up the data group.
    ///
    /// The write value of the quick call-up data group function is 0-9,
    /// and the corresponding data group data will be automatically called up
    /// after writing.
    ExtractM = 0x1D,
    /// __R/W__ - "Device status."
    ///
    /// Used to enter and exit sleep (screen off, ON/OFF button fading in and out red.)
    ///
    /// 0x00 = sleep/off
    /// 0x01 = awake/on
    Device = 0x1E,
    /// __R/W__ - MPPT switch.
    MpptSw = 0x1F,
    /// __R/W__ - MPPT maximum point coefficient.
    ///
    /// Manual suggests this should be between 0.75 - 0.85 (raw 75 - 85).
    MpptK = 0x20,
    /// __R/W__ - Full charging current. (When in MPPT?)
    BatFul = 0x21,
    /// __R/W__ - Constant power switch.
    CwSw = 0x22,
    /// __R/W__ - Constant power value.
    Cw = 0x23,
}

impl From<XyRegister> for u16 {
    fn from(value: XyRegister) -> Self {
        value as u16
    }
}

/// This enum represents known product model versions.
///
/// Use [`Self::raw_id`] and [`Self::from_raw`] to convert between `ProductModel` and raw
/// `MODEL` register values; do not cast variants with `as u16` because unconfirmed models do
/// not have known register IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductModel {
    /// This model's "MODEL" register value has not been confirmed.
    XYSK60S,
    /// This model's "MODEL" register value has not been confirmed.
    XYSK120S,
    /// This model's "MODEL" register value has not been confirmed.
    XYSK150S,
    /// This model's "MODEL" register value has not been confirmed.
    XY3606B,
    /// Confirmed (`22869` / `0x5955`).
    XY3607F,
    /// This model's "MODEL" register value has not been confirmed.
    XY6506,
    /// This model's "MODEL" register value has not been confirmed.
    XY6506S,
    /// This model's "MODEL" register value has not been confirmed.
    XY6509,
    /// This model's "MODEL" register value has not been confirmed.
    XY6509X,
    /// Confirmed (`25856` / `0x6500`).
    XY7025,
    /// Confirmed (`25857` / `0x6501`).
    XY12522,
    /// Confirmed on an XY-6020L V5.1 board (`25858` / `0x6502`).
    XY6020L,
}

impl ProductModel {
    /// Decode a raw `MODEL` register value into a known [`ProductModel`].
    pub const fn from_raw(raw: u16) -> Option<Self> {
        match raw {
            22869 => Some(Self::XY3607F),
            25856 => Some(Self::XY7025),
            25857 => Some(Self::XY12522),
            25858 => Some(Self::XY6020L),
            _ => None,
        }
    }

    /// Return the confirmed raw `MODEL` register ID for this model, if known.
    pub const fn raw_id(&self) -> Option<u16> {
        match self {
            Self::XY3607F => Some(22869),
            Self::XY7025 => Some(25856),
            Self::XY12522 => Some(25857),
            Self::XY6020L => Some(25858),
            _ => None,
        }
    }
}

/// Represents the two possible power supply control modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlMode {
    /// Constant voltage regulation mode.
    Cv,
    /// Constant current regulation mode.
    Cc,
}

impl From<u16> for ControlMode {
    fn from(value: u16) -> Self {
        if value != 0 {
            ControlMode::Cc
        } else {
            ControlMode::Cv
        }
    }
}

impl From<ControlMode> for u16 {
    fn from(value: ControlMode) -> Self {
        match value {
            ControlMode::Cv => 0x00,
            ControlMode::Cc => 0x01,
        }
    }
}

/// Used for setting and reading the unit used for temperature readings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum TemperatureUnit {
    Celsius = 0x00,
    Fahrenheit = 0x01,
}

impl TryFrom<u16> for TemperatureUnit {
    type Error = ();

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        match value {
            t if t == TemperatureUnit::Celsius as u16 => Ok(TemperatureUnit::Celsius),
            t if t == TemperatureUnit::Fahrenheit as u16 => Ok(TemperatureUnit::Fahrenheit),
            _ => Err(()),
        }
    }
}

/// All possible baud rates supported by the XY PSUs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum BaudRate {
    _9600 = 0,
    _14400 = 1,
    _19200 = 2,
    _38400 = 3,
    /// Note: some Sinilink register tables print `5600` (likely a typo for `56000`).
    /// Verify on your hardware before persisting a baud-rate change.
    _56000 = 4,
    /// Note: some Sinilink register tables print `576000` (likely a typo for `57600`).
    /// Verify on your hardware before persisting a baud-rate change.
    _57600 = 5,
    /// This is the default PSU baud rate.
    _115200 = 6,
    /// __Note:__ This baud rate is only supported by some of the PSU models.
    _2400 = 7,
    /// __Note:__ This baud rate is only supported by some of the PSU models.
    _4800 = 8,
}

impl From<BaudRate> for u16 {
    fn from(value: BaudRate) -> Self {
        value as u16
    }
}

impl TryFrom<u16> for BaudRate {
    type Error = ();

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        use BaudRate as BR;
        match value {
            x if x == BR::_9600 as u16 => Ok(BR::_9600),
            x if x == BR::_14400 as u16 => Ok(BR::_14400),
            x if x == BR::_19200 as u16 => Ok(BR::_19200),
            x if x == BR::_38400 as u16 => Ok(BR::_38400),
            x if x == BR::_56000 as u16 => Ok(BR::_56000),
            x if x == BR::_57600 as u16 => Ok(BR::_57600),
            x if x == BR::_115200 as u16 => Ok(BR::_115200),
            x if x == BR::_2400 as u16 => Ok(BR::_2400),
            x if x == BR::_4800 as u16 => Ok(BR::_4800),
            _ => Err(()),
        }
    }
}

/// Used to be less ambiguous about whether something is on or off.
#[repr(u16)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    /// Disabled.
    #[default]
    Off = 0x00,
    /// Enabled.
    On = 0x01,
}

impl core::ops::Not for State {
    type Output = Self;

    fn not(self) -> Self::Output {
        match self {
            State::Off => State::On,
            State::On => State::Off,
        }
    }
}

impl From<State> for u16 {
    fn from(value: State) -> Self {
        value as u16
    }
}

impl From<State> for bool {
    fn from(value: State) -> Self {
        match value {
            State::Off => false,
            State::On => true,
        }
    }
}

impl From<bool> for State {
    fn from(value: bool) -> Self {
        match value {
            true => State::On,
            false => State::Off,
        }
    }
}

/// Active protection status decoded from the `PROTECT` register (`0x0010`).
///
/// On Sinilink XY-series PSUs, register `0x0010` returns an integer fault code
/// (`0` = normal, `1..=11` = active protection fault).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectionStatus {
    /// `0`: Normal operation (no protection triggered).
    Normal,
    /// `1`: OVP — over-voltage protection.
    OverVoltage,
    /// `2`: OCP — over-current protection.
    OverCurrent,
    /// `3`: OPP — over-power protection.
    OverPower,
    /// `4`: LVP — input under-voltage protection.
    UnderVoltageInput,
    /// `5`: OAH — maximum output capacity protection.
    OverCapacity,
    /// `6`: OHP — maximum output time protection.
    OverTime,
    /// `7`: OTP — internal over-temperature protection.
    OverTemperatureInternal,
    /// `8`: OEP — over-energy / output protection.
    Oep,
    /// `9`: OWH — maximum energy output protection.
    OverEnergy,
    /// `10`: ICP — maximum input current protection.
    OverCurrentInput,
    /// `11`: ETP — external over-temperature protection.
    OverTemperatureExternal,
    /// Any unrecognized status code returned by the device.
    Unknown(u16),
}

impl ProtectionStatus {
    /// Returns `true` if any protection fault is active (i.e. status is not [`Self::Normal`]).
    pub const fn is_active(&self) -> bool {
        !matches!(self, Self::Normal)
    }
}

impl From<u16> for ProtectionStatus {
    fn from(value: u16) -> Self {
        match value {
            0 => Self::Normal,
            1 => Self::OverVoltage,
            2 => Self::OverCurrent,
            3 => Self::OverPower,
            4 => Self::UnderVoltageInput,
            5 => Self::OverCapacity,
            6 => Self::OverTime,
            7 => Self::OverTemperatureInternal,
            8 => Self::Oep,
            9 => Self::OverEnergy,
            10 => Self::OverCurrentInput,
            11 => Self::OverTemperatureExternal,
            other => Self::Unknown(other),
        }
    }
}

/// All possible supported brightness levels of the display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum BacklightBrightness {
    Level0 = 0x00,
    Level1 = 0x01,
    Level2 = 0x02,
    Level3 = 0x03,
    Level4 = 0x04,
    Level5 = 0x05,
}

impl TryFrom<u16> for BacklightBrightness {
    type Error = ();

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        use BacklightBrightness as BB;
        match value {
            x if x == BB::Level0 as u16 => Ok(BB::Level0),
            x if x == BB::Level1 as u16 => Ok(BB::Level1),
            x if x == BB::Level2 as u16 => Ok(BB::Level2),
            x if x == BB::Level3 as u16 => Ok(BB::Level3),
            x if x == BB::Level4 as u16 => Ok(BB::Level4),
            x if x == BB::Level5 as u16 => Ok(BB::Level5),
            _ => Err(()),
        }
    }
}

/// Simple type to represent temperature depending on the unit used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temperature {
    Fahrenheit(i16),
    Celsius(i16),
}

impl Temperature {
    /// Create a [`Temperature`] from a value in tenths of a degree (deci-degrees, `0.1°` C/F),
    /// rounding to the nearest whole degree (half away from zero).
    ///
    /// E.g. `294` => `29.4°` rounded to `29°`; `295` => `29.5°` rounded to `30°`.
    pub const fn from_deci(value: i16, unit: TemperatureUnit) -> Self {
        let rounded = Self::div_10_and_round(value as i32);
        Self::new(rounded, unit)
    }

    /// Deprecated alias for [`Self::from_deci`]. Raw register values are in deci-degrees (`0.1°`).
    #[deprecated(
        note = "use `Temperature::from_deci`; raw values are in tenths of a degree (0.1°)"
    )]
    pub const fn from_centi(value: u16, unit: TemperatureUnit) -> Self {
        Self::from_deci(value as i16, unit)
    }

    pub const fn new(value: i16, unit: TemperatureUnit) -> Self {
        match unit {
            TemperatureUnit::Celsius => Self::Celsius(value),
            TemperatureUnit::Fahrenheit => Self::Fahrenheit(value),
        }
    }

    /// Convert this temperature into Celsius.
    pub const fn as_celsius(&self) -> i16 {
        match *self {
            Self::Celsius(inner) => inner,
            Self::Fahrenheit(inner) => Self::f_to_c(inner),
        }
    }

    /// Convert this temperature into Fahrenheit.
    pub const fn as_fahrenheit(&self) -> i16 {
        match *self {
            Self::Celsius(inner) => Self::c_to_f(inner),
            Self::Fahrenheit(inner) => inner,
        }
    }

    /// Convert this temperature into a target temperature unit.
    pub const fn as_unit(&self, unit: TemperatureUnit) -> i16 {
        match unit {
            TemperatureUnit::Celsius => self.as_celsius(),
            TemperatureUnit::Fahrenheit => self.as_fahrenheit(),
        }
    }

    /// Convert Fahrenheit to Celsius with round-half-away-from-zero.
    const fn f_to_c(temp_f: i16) -> i16 {
        let numerator = (temp_f as i32 - 32) * 5;
        let rounded = if numerator >= 0 {
            (numerator + 4) / 9
        } else {
            (numerator - 4) / 9
        };
        rounded as i16
    }

    /// Convert Celsius to Fahrenheit with round-half-away-from-zero (saturating to `i16`).
    const fn c_to_f(temp_c: i16) -> i16 {
        let numerator = (temp_c as i32) * 9;
        let scaled = if numerator >= 0 {
            (numerator + 2) / 5
        } else {
            (numerator - 2) / 5
        };
        let result = scaled + 32;
        if result > i16::MAX as i32 {
            i16::MAX
        } else if result < i16::MIN as i32 {
            i16::MIN
        } else {
            result as i16
        }
    }

    const fn div_10_and_round(value: i32) -> i16 {
        let rounded = if value >= 0 {
            (value + 5) / 10
        } else {
            (value - 5) / 10
        };
        rounded as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperature_conversions() {
        let temp = Temperature::Celsius(10);
        assert_eq!(temp.as_celsius(), 10);
        assert_eq!(temp.as_fahrenheit(), 50);

        let temp = Temperature::Celsius(21);
        assert_eq!(temp.as_fahrenheit(), 70);

        let temp = Temperature::Fahrenheit(70);
        assert_eq!(temp.as_fahrenheit(), 70);
        assert_eq!(temp.as_celsius(), 21);
    }

    #[test]
    fn test_temperature_high_celsius_does_not_overflow() {
        let temp = Temperature::Celsius(1000);
        assert_eq!(temp.as_fahrenheit(), 1832);
    }

    #[test]
    fn test_temperature_freezing_and_below_does_not_panic() {
        assert_eq!(Temperature::Fahrenheit(32).as_celsius(), 0);
        assert_eq!(Temperature::Fahrenheit(20).as_celsius(), -7);
        assert_eq!(Temperature::Fahrenheit(0).as_celsius(), -18);
        assert_eq!(Temperature::Fahrenheit(-40).as_celsius(), -40);
        assert_eq!(Temperature::Celsius(-40).as_fahrenheit(), -40);
    }

    #[test]
    fn test_temperature_from_deci_rounding() {
        assert_eq!(
            Temperature::from_deci(294, TemperatureUnit::Celsius),
            Temperature::Celsius(29)
        );
        assert_eq!(
            Temperature::from_deci(295, TemperatureUnit::Celsius),
            Temperature::Celsius(30)
        );
        assert_eq!(
            Temperature::from_deci(-15, TemperatureUnit::Celsius),
            Temperature::Celsius(-2)
        );
    }

    #[test]
    fn test_protection_status_integer_codes() {
        assert_eq!(ProtectionStatus::from(0), ProtectionStatus::Normal);
        assert!(!ProtectionStatus::Normal.is_active());
        assert_eq!(ProtectionStatus::from(1), ProtectionStatus::OverVoltage);
        assert!(ProtectionStatus::OverVoltage.is_active());
        assert_eq!(ProtectionStatus::from(2), ProtectionStatus::OverCurrent);
        assert_eq!(ProtectionStatus::from(3), ProtectionStatus::OverPower);
        assert_eq!(
            ProtectionStatus::from(4),
            ProtectionStatus::UnderVoltageInput
        );
        assert_eq!(ProtectionStatus::from(5), ProtectionStatus::OverCapacity);
        assert_eq!(ProtectionStatus::from(6), ProtectionStatus::OverTime);
        assert_eq!(
            ProtectionStatus::from(7),
            ProtectionStatus::OverTemperatureInternal
        );
        assert_eq!(ProtectionStatus::from(8), ProtectionStatus::Oep);
        assert_eq!(ProtectionStatus::from(9), ProtectionStatus::OverEnergy);
        assert_eq!(
            ProtectionStatus::from(10),
            ProtectionStatus::OverCurrentInput
        );
        assert_eq!(
            ProtectionStatus::from(11),
            ProtectionStatus::OverTemperatureExternal
        );
        assert_eq!(ProtectionStatus::from(42), ProtectionStatus::Unknown(42));
    }

    #[test]
    fn test_baud_rate_encoding() {
        assert_eq!(BaudRate::try_from(4), Ok(BaudRate::_56000));
        assert_eq!(BaudRate::try_from(5), Ok(BaudRate::_57600));
        assert_eq!(BaudRate::try_from(6), Ok(BaudRate::_115200));
        assert!(BaudRate::try_from(9).is_err());
    }

    #[test]
    fn test_product_model_from_raw() {
        assert_eq!(ProductModel::from_raw(22869), Some(ProductModel::XY3607F));
        assert_eq!(ProductModel::from_raw(25856), Some(ProductModel::XY7025));
        assert_eq!(ProductModel::from_raw(25857), Some(ProductModel::XY12522));
        assert_eq!(ProductModel::from_raw(25858), Some(ProductModel::XY6020L));
        assert_eq!(ProductModel::from_raw(0), None);
        assert_eq!(ProductModel::from_raw(22870), None);
        assert_eq!(ProductModel::XY6506.raw_id(), None);
    }
}
