use crate::{
    error::{Error, Result},
    preset::{PresetGroup, ProtectionConfig},
    register::{
        BacklightBrightness, BaudRate, ControlMode, ProductModel, ProtectionStatus, State,
        Temperature, TemperatureUnit, XyRegister,
    },
    scaling::ScalingFactors,
};
use embedded_io::Error as _;
use fugit::Duration;

/// You can create an `XyPsu` using any interface which implements [`embedded_io::Read`] & [`embedded_io::Write`].
///
/// For its methods, we generally use the nomenclature that "set" means to write a configuration,
/// "get" means to read back a configuration value, and "read" means to get a measured value.
///
/// Blocking transports should configure a read timeout if bounded response latency is required.
pub struct XyPsu<S: embedded_io::Read + embedded_io::Write, const L: usize = 128> {
    interface: S,
    /// Default for PSU is `0x01` (valid unicast Modbus unit IDs: `1..=247`).
    unit_id: u8,
    /// Scaling factors for this PSU model. Lazily loaded on first use of scaled functions.
    scaling: Option<ScalingFactors>,
}

impl<S: embedded_io::Read + embedded_io::Write, const L: usize> XyPsu<S, L> {
    /// Create a new `XyPsu` instance with the given interface and Modbus unit ID (`1..=247`).
    ///
    /// Scaling factors are lazily loaded on first use of scaled measurement functions.
    /// You can manually specify scaling factors using [`Self::set_scaling_factors`].
    ///
    /// Use [`Self::try_new`] to validate `unit_id` at construction time.
    pub fn new(interface: S, unit_id: u8) -> Self {
        Self {
            interface,
            unit_id,
            scaling: None,
        }
    }

    /// Create a new `XyPsu` instance after validating that `unit_id` is in `1..=247`.
    pub fn try_new(interface: S, unit_id: u8) -> Result<Self, S::Error> {
        if !(1..=247).contains(&unit_id) {
            return Err(Error::InvalidRange);
        }
        Ok(Self::new(interface, unit_id))
    }

    /// Consume the driver and return the underlying serial interface.
    pub fn into_inner(self) -> S {
        self.interface
    }

    /// Manually set the scaling factors for this PSU.
    ///
    /// This allows you to override the automatic scaling factor detection for models
    /// with unknown or unverified scaling factors. Once set, these scaling factors will
    /// be used for all scaled measurement and configuration functions.
    pub fn set_scaling_factors(&mut self, scaling: ScalingFactors) {
        self.scaling = Some(scaling);
    }

    /// Ensure scaling factors are loaded for this PSU model.
    ///
    /// This is called automatically by scaled measurement functions.
    /// If the model's scaling factors are unknown, returns [`Error::ScalingNotAvailable`].
    pub(crate) fn ensure_scaling(&mut self) -> Result<ScalingFactors, S::Error> {
        if let Some(scaling) = self.scaling {
            return Ok(scaling);
        }

        let model = match self.get_product_model() {
            Ok(model) => model,
            Err(Error::UnknownModel(_)) => return Err(Error::ScalingNotAvailable),
            Err(e) => return Err(e),
        };
        let scaling = model.scaling_factors().ok_or(Error::ScalingNotAvailable)?;

        self.scaling = Some(scaling);
        Ok(scaling)
    }

    /// Return the measured output voltage in millivolts.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    pub fn read_output_voltage_mv(&mut self) -> Result<u32, S::Error> {
        let scaling = self.ensure_scaling()?;
        let raw = self.read_modbus_single(XyRegister::VOut)?;
        Ok(scaling.raw_to_voltage_mv(raw)?)
    }

    /// Return the measured supply input voltage in millivolts.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    pub fn read_input_voltage_mv(&mut self) -> Result<u32, S::Error> {
        let scaling = self.ensure_scaling()?;
        let raw = self.read_modbus_single(XyRegister::UIn)?;
        Ok(scaling.raw_to_voltage_mv(raw)?)
    }

    /// Return the measured output current in milliamps.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    pub fn read_current_ma(&mut self) -> Result<u32, S::Error> {
        let scaling = self.ensure_scaling()?;
        let raw = self.read_modbus_single(XyRegister::IOut)?;
        Ok(scaling.raw_to_current_ma(raw)?)
    }

    /// Return the measured output power in milliwatts.
    ///
    /// Uses `measured_power_divisor` from the model's [`ScalingFactors`].
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    pub fn read_power_mw(&mut self) -> Result<u32, S::Error> {
        let scaling = self.ensure_scaling()?;
        let raw = self.read_modbus_single(XyRegister::Power)?;
        Ok(scaling.raw_to_measured_power_mw(raw)?)
    }

    /// Return the measured output energy in milliwatt-hours.
    ///
    /// Reads `WhLow` and `WhHigh` atomically in a single Modbus transaction and applies
    /// the model's `measured_energy_divisor`.
    pub fn read_energy_mwh(&mut self) -> Result<u32, S::Error> {
        let scaling = self.ensure_scaling()?;
        let regs = self.read_modbus_bulk(XyRegister::WhLow as u16, 2)?;
        let raw = u32::from(regs[0]) | (u32::from(regs[1]) << 16);
        Ok(scaling.raw_to_measured_energy_mwh(raw)?)
    }

    /// Return the measured output capacity in milliamp-hours.
    ///
    /// Reads `AhLow` and `AhHigh` atomically in a single Modbus transaction and applies
    /// the model's `measured_capacity_divisor`.
    pub fn read_capacity_mah(&mut self) -> Result<u32, S::Error> {
        let scaling = self.ensure_scaling()?;
        let regs = self.read_modbus_bulk(XyRegister::AhLow as u16, 2)?;
        let raw = u32::from(regs[0]) | (u32::from(regs[1]) << 16);
        Ok(scaling.raw_to_measured_capacity_mah(raw)?)
    }

    /// Return the duration that the output has been enabled.
    ///
    /// Reads `OutH`, `OutM`, and `OutS` atomically in a single Modbus transaction.
    pub fn read_output_time(&mut self) -> Result<Duration<u32, 1, 1>, S::Error> {
        let regs = self.read_modbus_bulk(XyRegister::OutH as u16, 3)?;
        let duration = Duration::<u32, 1, 1>::hours(u32::from(regs[0]))
            + Duration::<u32, 1, 1>::minutes(u32::from(regs[1]))
            + Duration::<u32, 1, 1>::secs(u32::from(regs[2]));
        Ok(duration)
    }

    /// Return the measured internal temperature.
    ///
    /// Unit of measurement depends on setting.
    pub fn read_temperature_internal(&mut self) -> Result<Temperature, S::Error> {
        let unit = self.get_temperature_unit()?;
        let temp_internal_raw = self.read_modbus_single(XyRegister::TIn)?;
        Ok(Temperature::from_deci(temp_internal_raw as i16, unit))
    }

    /// Return the measured external temperature sensor.
    ///
    /// Unit of measurement depends on setting. See [`Self::set_temperature_unit`].
    pub fn read_temperature_external(&mut self) -> Result<Temperature, S::Error> {
        let unit = self.get_temperature_unit()?;
        let temp_external_raw = self.read_modbus_single(XyRegister::TEx)?;
        Ok(Temperature::from_deci(temp_external_raw as i16, unit))
    }

    /// Enable/disable the key lock.
    pub fn set_lock_state(&mut self, state: impl Into<State>) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::Lock, state.into() as u16)?;
        Ok(())
    }

    /// Get the current state of the key lock.
    pub fn get_lock_state(&mut self) -> Result<State, S::Error> {
        let value = self.read_modbus_single(XyRegister::Lock)?;
        Ok(State::from(value != 0))
    }

    /// Get the currently active control mode (CV or CC).
    pub fn get_current_control_mode(&mut self) -> Result<ControlMode, S::Error> {
        let value = self.read_modbus_single(XyRegister::CvCc)?;
        Ok(ControlMode::from(value))
    }

    /// Enable/disable the output.
    pub fn set_output_state(&mut self, state: impl Into<State>) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::OnOff, state.into() as u16)?;
        Ok(())
    }

    /// Read whether the output is enabled or disabled.
    pub fn get_output_state(&mut self) -> Result<State, S::Error> {
        let value = self.read_modbus_single(XyRegister::OnOff)?;
        Ok(State::from(value != 0))
    }

    /// Read the current firmware version.
    ///
    /// Decimal value of `136` -> `v1.3.6`.
    pub fn get_firmware_version(&mut self) -> Result<u16, S::Error> {
        self.read_modbus_single(XyRegister::Version)
    }

    /// Set the Modbus unit ID of this PSU (`1..=247`).
    ///
    /// Appears to only be applied after a power cycle.
    pub fn set_slave_address(&mut self, address: u8) -> Result<(), S::Error> {
        if !(1..=247).contains(&address) {
            return Err(Error::InvalidRange);
        }
        self.write_modbus_single(XyRegister::SlaveAdd, u16::from(address))
    }

    /// Get the current Modbus unit ID of this PSU.
    pub fn get_slave_address(&mut self) -> Result<u8, S::Error> {
        let value = self.read_modbus_single(XyRegister::SlaveAdd)?;
        let address = u8::try_from(value)?;
        Ok(address)
    }

    /// Sets the configured baud rate on the PSU.
    ///
    /// Appears to only be applied after a power cycle.
    #[deprecated(note = "use `set_baud_rate` instead")]
    pub fn set_baudrate(&mut self, baud_rate: BaudRate) -> Result<(), S::Error> {
        self.set_baud_rate(baud_rate)
    }

    /// Reads the configured baud rate on the PSU.
    pub fn get_baudrate(&mut self) -> Result<BaudRate, S::Error> {
        let value = self.read_modbus_single(XyRegister::BaudRateL)?;
        BaudRate::try_from(value).map_err(|_| Error::InvalidResponse)
    }

    /// Set the temperature unit to use.
    pub fn set_temperature_unit(&mut self, unit: TemperatureUnit) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::FC, unit as u16)
    }

    /// Return the temperature unit in use.
    pub fn get_temperature_unit(&mut self) -> Result<TemperatureUnit, S::Error> {
        let value = self.read_modbus_single(XyRegister::FC)?;
        TemperatureUnit::try_from(value).map_err(|_| Error::InvalidResponse)
    }

    /// Set the output target voltage. Value supplied in millivolts.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    pub fn set_output_voltage_mv(&mut self, voltage_mv: u32) -> Result<(), S::Error> {
        let scaling = self.ensure_scaling()?;
        let raw = scaling.voltage_mv_to_raw(voltage_mv)?;
        self.write_modbus_single(XyRegister::VSet, raw)
    }

    /// Get the current output target voltage. Value returned in millivolts.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    pub fn get_output_voltage_mv(&mut self) -> Result<u32, S::Error> {
        let scaling = self.ensure_scaling()?;
        let raw = self.read_modbus_single(XyRegister::VSet)?;
        Ok(scaling.raw_to_voltage_mv(raw)?)
    }

    /// Set the output current limit. Value supplied in milliamps.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    pub fn set_current_limit_ma(&mut self, current_ma: u32) -> Result<(), S::Error> {
        let scaling = self.ensure_scaling()?;
        let raw = scaling.current_ma_to_raw(current_ma)?;
        self.write_modbus_single(XyRegister::ISet, raw)
    }

    /// Get the current output current limit value. Value returned in milliamps.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    pub fn get_current_limit_ma(&mut self) -> Result<u32, S::Error> {
        let scaling = self.ensure_scaling()?;
        let raw = self.read_modbus_single(XyRegister::ISet)?;
        Ok(scaling.raw_to_current_ma(raw)?)
    }

    /// Returns the raw register value for `MODEL` -> product model.
    ///
    /// See [`Self::get_product_model`] for a method which tries to interpret this data.
    pub fn get_product_model_raw(&mut self) -> Result<u16, S::Error> {
        self.read_modbus_single(XyRegister::Model)
    }

    /// Returns the interpreted product model.
    ///
    /// Only models where the ID has been observed are recognized; unrecognized IDs return
    /// [`Error::UnknownModel`] instead of panicking.
    pub fn get_product_model(&mut self) -> Result<ProductModel, S::Error> {
        let raw = self.get_product_model_raw()?;
        ProductModel::from_raw(raw).ok_or(Error::UnknownModel(raw))
    }

    /// Configure the baud rate of the PSU.
    ///
    /// Appears to only be applied after a power cycle.
    pub fn set_baud_rate(&mut self, baud_rate: BaudRate) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::BaudRateL, baud_rate)
    }

    /// Return which protection has been triggered, if any.
    pub fn get_protection_status(&mut self) -> Result<ProtectionStatus, S::Error> {
        let raw = self.read_modbus_single(XyRegister::Protect)?;
        Ok(ProtectionStatus::from(raw))
    }

    /// Clear any active protection flags.
    pub fn clear_protections(&mut self) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::Protect, 0x00_u16)
    }

    /// Set the backlight brightness level.
    pub fn set_backlight(&mut self, level: BacklightBrightness) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::BLed, level as u16)
    }

    /// Get the current backlight brightness level.
    pub fn get_backlight(&mut self) -> Result<BacklightBrightness, S::Error> {
        let value = self.read_modbus_single(XyRegister::BLed)?;
        BacklightBrightness::try_from(value).map_err(|_| Error::InvalidResponse)
    }

    /// Enable/disable the buzzer.
    pub fn set_buzzer_enabled(&mut self, state: impl Into<State>) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::Buzzer, state.into() as u16)
    }

    /// Get the current buzzer enable state.
    pub fn get_buzzer_enabled(&mut self) -> Result<State, S::Error> {
        let value = self.read_modbus_single(XyRegister::Buzzer)?;
        Ok(State::from(value != 0))
    }

    /// Activate preset by index.
    pub fn set_active_preset(&mut self, group: impl Into<PresetGroup>) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::ExtractM, group.into() as u16)
    }

    /// Get the currently active preset group.
    ///
    /// Returns the preset group (0-9) that is currently active on the PSU.
    pub fn get_active_preset(&mut self) -> Result<PresetGroup, S::Error> {
        let value = self.read_modbus_single(XyRegister::ExtractM)?;
        PresetGroup::try_from(value).map_err(|_| Error::InvalidResponse)
    }

    /// Enter or exit sleep mode (screen off, ON/OFF button fading in and out red).
    pub fn set_sleep_state(&mut self, activate_sleep: impl Into<State>) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::Device, !activate_sleep.into() as u16)
    }

    /// Get whether the device is currently in sleep mode.
    ///
    /// Returns [`State::On`] when sleeping (`Device == 0`) and [`State::Off`] when awake (`Device == 1`).
    pub fn get_sleep_state(&mut self) -> Result<State, S::Error> {
        match self.read_modbus_single(XyRegister::Device)? {
            0 => Ok(State::On),
            1 => Ok(State::Off),
            _ => Err(Error::InvalidResponse),
        }
    }

    /// Enable or disable MPPT functionality.
    pub fn set_mppt_enabled(&mut self, state: impl Into<State>) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::MpptSw, state.into() as u16)
    }

    /// Get whether MPPT is currently enabled or disabled.
    pub fn get_mppt_enabled(&mut self) -> Result<State, S::Error> {
        let value = self.read_modbus_single(XyRegister::MpptSw)?;
        Ok(State::from(value != 0))
    }

    /// Set the MPPT coefficient. Recommended [`75` - `85`].
    ///
    /// Note: Value passed in is 100x bigger than shown on screen (e.g. `0.75` => `75`).
    pub fn set_mppt_k_value(&mut self, mppt_k: u16) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::MpptK, mppt_k)
    }

    /// Get the current MPPT coefficient. Default value of `80`.
    ///
    /// Value returned is 100x what is shown on the display
    /// (e.g. `0.75` on display => `75` returned by this function).
    pub fn get_mppt_k_value(&mut self) -> Result<u16, S::Error> {
        self.read_modbus_single(XyRegister::MpptK)
    }

    /// Enable or disable constant power mode.
    pub fn set_constant_power_enabled(&mut self, state: impl Into<State>) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::CwSw, state.into() as u16)
    }

    /// Get whether constant power mode is currently enabled or disabled.
    pub fn get_constant_power_enabled(&mut self) -> Result<State, S::Error> {
        let value = self.read_modbus_single(XyRegister::CwSw)?;
        Ok(State::from(value != 0))
    }

    /// Set the constant power level register (`Cw`).
    ///
    /// This can be set without enabling constant power mode.
    pub fn set_constant_power_level(&mut self, power_raw: u16) -> Result<(), S::Error> {
        self.write_modbus_single(XyRegister::Cw, power_raw)
    }

    /// Get the current constant power level register (`Cw`).
    ///
    /// This can be read without enabling constant power mode.
    pub fn get_constant_power_level(&mut self) -> Result<u16, S::Error> {
        self.read_modbus_single(XyRegister::Cw)
    }

    /// Write an entire request frame and flush, retrying `Interrupted` without
    /// retransmitting already-written bytes and mapping `TimedOut` to [`Error::Timeout`].
    fn write_all_and_flush(&mut self, mut buf: &[u8]) -> Result<(), S::Error> {
        while !buf.is_empty() {
            match self.interface.write(buf) {
                Ok(0) => return Err(Error::UnexpectedEof),
                Ok(n) => {
                    let n = n.min(buf.len());
                    buf = &buf[n..];
                }
                Err(e) if e.kind() == embedded_io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == embedded_io::ErrorKind::TimedOut => {
                    return Err(Error::Timeout);
                }
                Err(e) => return Err(Error::SerialError(e)),
            }
        }

        loop {
            match self.interface.flush() {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == embedded_io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == embedded_io::ErrorKind::TimedOut => {
                    return Err(Error::Timeout);
                }
                Err(e) => return Err(Error::SerialError(e)),
            }
        }
    }

    /// Send a Modbus RTU request frame and read back the exact expected response frame
    /// (or a 5-byte Modbus exception frame).
    fn send_and_receive_rtu(
        &mut self,
        request: &[u8],
        expected_func: u8,
        expected_normal_len: usize,
        expected_data_bytes: Option<usize>,
    ) -> Result<heapless::Vec<u8, L>, S::Error> {
        if expected_normal_len > L || 5 > L {
            return Err(Error::BufferError);
        }

        self.write_all_and_flush(request)?;

        let mut resp: heapless::Vec<u8, L> = heapless::Vec::new();
        let mut expected_len = expected_normal_len;
        let mut temp_buf = [0u8; 64];

        while resp.len() < expected_len {
            // Read at most the minimum RTU frame size (5 bytes) until we have inspected the
            // function byte so a 5-byte Modbus exception never consumes trailing buffered bytes.
            let stage_target = if resp.len() < 5 { 5 } else { expected_len };
            let remaining = stage_target - resp.len();
            let to_read = remaining.min(temp_buf.len());

            match self.interface.read(&mut temp_buf[..to_read]) {
                Ok(0) => return Err(Error::UnexpectedEof),
                Ok(bytes_read) => {
                    let bytes_read = bytes_read.min(to_read);
                    resp.extend_from_slice(&temp_buf[..bytes_read])
                        .map_err(|_| Error::BufferError)?;

                    if resp.len() >= 2 {
                        let func = resp[1];
                        if func == (expected_func | 0x80) {
                            expected_len = 5;
                        } else if func != expected_func {
                            return Err(Error::InvalidResponse);
                        } else if let Some(data_bytes) = expected_data_bytes
                            && resp.len() >= 3
                            && usize::from(resp[2]) != data_bytes
                        {
                            return Err(Error::InvalidResponse);
                        }
                    }
                }
                Err(e) if e.kind() == embedded_io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == embedded_io::ErrorKind::TimedOut => {
                    return Err(Error::Timeout);
                }
                Err(e) => return Err(Error::SerialError(e)),
            }
        }

        Ok(resp)
    }

    /// Write to a single register of the PSU.
    pub fn write_modbus_single(
        &mut self,
        register: impl Into<u16>,
        data: impl Into<u16>,
    ) -> Result<(), S::Error> {
        let mut req_buf: heapless::Vec<u8, L> = heapless::Vec::new();
        let mut req = rmodbus::client::ModbusRequest::new(self.unit_id, rmodbus::ModbusProto::Rtu);
        req.generate_set_holding(register.into(), data.into(), &mut req_buf)?;

        let resp_buf = self.send_and_receive_rtu(&req_buf, 0x06, 8, None)?;

        req.parse_ok(&resp_buf)?;
        if resp_buf.as_slice() != req_buf.as_slice() {
            return Err(Error::InvalidResponse);
        }

        Ok(())
    }

    /// Write to multiple, sequential PSU registers (Modbus FC16, `1..=123` registers).
    pub fn write_modbus_bulk(
        &mut self,
        start_register: impl Into<u16>,
        data: impl AsRef<[u16]>,
    ) -> Result<(), S::Error> {
        let start_register = start_register.into();
        let data = data.as_ref();

        if !(1..=123).contains(&data.len()) || usize::from(start_register) + data.len() > 65_536 {
            return Err(Error::InvalidRange);
        }

        let mut req_buf: heapless::Vec<u8, L> = heapless::Vec::new();
        let mut req = rmodbus::client::ModbusRequest::new(self.unit_id, rmodbus::ModbusProto::Rtu);
        req.generate_set_holdings_bulk(start_register, data, &mut req_buf)?;

        let resp_buf = self.send_and_receive_rtu(&req_buf, 0x10, 8, None)?;

        req.parse_ok(&resp_buf)?;
        if resp_buf.len() != 8 || resp_buf[..6] != req_buf[..6] {
            return Err(Error::InvalidResponse);
        }

        Ok(())
    }

    /// Read a single register from the PSU.
    pub fn read_modbus_single(&mut self, register: impl Into<u16>) -> Result<u16, S::Error> {
        let regs = self.read_modbus_bulk(register.into(), 1)?;
        regs.first().copied().ok_or(Error::InvalidResponse)
    }

    /// Read multiple sequential registers from the PSU (`1..=64` registers).
    ///
    /// Returns a vector of `u16` values representing the register contents.
    fn read_modbus_bulk(
        &mut self,
        start_register: u16,
        count: u16,
    ) -> Result<heapless::Vec<u16, 64>, S::Error> {
        if !(1..=64).contains(&count) || usize::from(start_register) + usize::from(count) > 65_536 {
            return Err(Error::InvalidRange);
        }

        let mut req_buf: heapless::Vec<u8, L> = heapless::Vec::new();
        let mut req = rmodbus::client::ModbusRequest::new(self.unit_id, rmodbus::ModbusProto::Rtu);
        req.generate_get_holdings(start_register, count, &mut req_buf)?;

        let expected_data_bytes = usize::from(count) * 2;
        let expected_response_size = 5 + expected_data_bytes;
        let resp_buf = self.send_and_receive_rtu(
            &req_buf,
            0x03,
            expected_response_size,
            Some(expected_data_bytes),
        )?;

        // Validate CRC, unit ID, function code, and surface Modbus exception codes.
        req.parse_ok(&resp_buf)?;

        if resp_buf.len() != expected_response_size
            || usize::from(resp_buf[2]) != expected_data_bytes
        {
            return Err(Error::InvalidResponse);
        }

        let mut parsed_data: heapless::Vec<u16, 64> = heapless::Vec::new();
        req.parse_u16(&resp_buf, &mut parsed_data)?;

        if parsed_data.len() != usize::from(count) {
            return Err(Error::InvalidResponse);
        }

        Ok(parsed_data)
    }

    /// Get the current protection configuration from the active preset.
    ///
    /// This reads the protection settings from the currently active preset group
    /// and returns them as a [`ProtectionConfig`] struct.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    ///
    /// # For Unknown Models
    ///
    /// ```ignore
    /// let scaling = ScalingFactors::try_new(10, 10, 100, 10, 10)?;
    /// psu.set_scaling_factors(scaling);
    /// let protections = psu.get_protections()?;
    /// ```
    pub fn get_protections(&mut self) -> Result<ProtectionConfig, S::Error> {
        use crate::preset::XyPresetOffsets as XPO;

        #[inline]
        fn idx(register: XPO) -> usize {
            (register as usize) - (XPO::SLvp as usize)
        }

        let scaling = self.ensure_scaling()?;
        let group = self.get_active_preset()?;
        let start_address = XPO::SLvp.address_in_group(group);

        // Read SLvp (0x02) through SEtp (0x0E): 13 registers
        let registers = self.read_modbus_bulk(start_address, 13)?;
        let temp_unit = self.get_temperature_unit()?;

        let under_voltage_mv = scaling.raw_to_voltage_mv(registers[idx(XPO::SLvp)])?;
        let over_voltage_mv = scaling.raw_to_voltage_mv(registers[idx(XPO::SOvp)])?;
        let over_current_ma = scaling.raw_to_current_ma(registers[idx(XPO::SOcp)])?;
        let over_power_mw = scaling.raw_to_power_mw(registers[idx(XPO::SOpp)])?;
        let over_time = Duration::<u32, 1, 1>::hours(u32::from(registers[idx(XPO::SOhpH)]))
            + Duration::<u32, 1, 1>::minutes(u32::from(registers[idx(XPO::SoHpM)]));

        let raw_capacity =
            u32::from(registers[idx(XPO::SOahL)]) | (u32::from(registers[idx(XPO::SOahH)]) << 16);
        let over_capacity_mah = scaling.raw_to_capacity_mah(raw_capacity)?;

        let raw_energy =
            u32::from(registers[idx(XPO::SOwhL)]) | (u32::from(registers[idx(XPO::SOwhH)]) << 16);
        let over_energy_mwh = scaling.raw_to_energy_mwh(raw_energy)?;

        let decode_temp = |raw: u16| -> Result<Option<Temperature>, S::Error> {
            if raw == 0 {
                Ok(None)
            } else {
                let signed = i16::try_from(raw).map_err(|_| Error::InvalidResponse)?;
                Ok(Some(Temperature::new(signed, temp_unit)))
            }
        };

        let over_temperature = decode_temp(registers[idx(XPO::SOtp)])?;
        let external_over_temperature = decode_temp(registers[idx(XPO::SEtp)])?;

        Ok(ProtectionConfig {
            under_voltage_mv,
            over_voltage_mv,
            over_current_ma,
            over_power_mw,
            over_time,
            over_capacity_mah,
            over_energy_mwh,
            over_temperature,
            external_over_temperature,
        })
    }

    /// Set protection levels of the active preset group without altering its
    /// stored voltage (`VSet`), current (`ISet`), or output-on-load (`SIni`) registers.
    ///
    /// # Partial-update semantics
    ///
    /// Because `SIni` (`0x0D`) sits between `SOtp` (`0x0C`) and `SEtp` (`0x0E`), this method
    /// issues two Modbus write transactions: a bulk write for `SLvp..=SOtp` (11 registers)
    /// followed by a single-register write for `SEtp`. If the second transaction fails,
    /// `SLvp..=SOtp` will already have been updated on the PSU.
    ///
    /// Requires known scaling factors for the PSU model. Returns [`Error::ScalingNotAvailable`]
    /// if the model's scaling factors are unknown.
    ///
    /// # For Unknown Models
    ///
    /// ```ignore
    /// let scaling = ScalingFactors::try_new(10, 10, 100, 10, 10)?;
    /// psu.set_scaling_factors(scaling);
    /// psu.set_protections(protection_config)?;
    /// ```
    pub fn set_protections(
        &mut self,
        protection_settings: ProtectionConfig,
    ) -> Result<(), S::Error> {
        use crate::preset::XyPresetOffsets as XPO;

        let scaling = self.ensure_scaling()?;
        let group = self.get_active_preset()?;
        let temp_unit = self.get_temperature_unit()?;

        let core_regs = protection_settings.encode_registers(temp_unit, scaling)?;
        let ext_temp_reg = protection_settings.encode_external_temperature(temp_unit)?;

        // Write SLvp..=SOtp (11 contiguous registers) without touching VSet, ISet, or SIni.
        let core_start = XPO::SLvp.address_in_group(group);
        self.write_modbus_bulk(core_start, core_regs)?;

        // Write SEtp independently without touching SIni (which sits at offset 0x0D).
        let etp_addr = XPO::SEtp.address_in_group(group);
        self.write_modbus_single(etp_addr, ext_temp_reg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_serial::{
        FlushAction, MockSerial, MockSerialErrorKind, ScriptedSerial, WriteAction,
        exception_response, fc03_response, fc06_response, fc16_response,
    };

    #[test]
    fn test_write_modbus_single() {
        let mut mock_serial = MockSerial::new();
        let ideal_written = [0x01, 0x06, 0x00, 0x10, 0x12, 0x34, 0x85, 0x78];
        mock_serial.set_read_data(ideal_written.as_slice()).unwrap();

        let mut psu: XyPsu<MockSerial, 128> = XyPsu::new(mock_serial, 0x01);

        let result = psu.write_modbus_single(0x10u16, 0x1234u16);
        assert!(result.is_ok());

        let written_data = psu.interface.written_data();
        assert_eq!(written_data, ideal_written.as_slice());
        assert_eq!(written_data.len(), 8);
    }

    #[test]
    fn test_read_modbus_single_bad_crc() {
        let mut mock_serial = MockSerial::new();

        // 7-byte FC03 response with invalid CRC
        let response_data = [0x01, 0x03, 0x02, 0x56, 0x78, 0x00, 0x00];
        mock_serial.set_read_data(&response_data).unwrap();

        let mut psu: XyPsu<MockSerial, 128> = XyPsu::new(mock_serial, 0x01);

        let result = psu.read_modbus_single(0x20u16);

        let written_data = psu.interface.written_data();
        assert_eq!(written_data[0], 0x01);
        assert_eq!(written_data[1], 0x03);
        assert_eq!(written_data[2], 0x00);
        assert_eq!(written_data[3], 0x20);
        assert_eq!(written_data[4], 0x00);
        assert_eq!(written_data[5], 0x01);
        assert_eq!(written_data.len(), 8);

        assert!(
            matches!(
                result,
                Err(Error::ModbusError(rmodbus::ErrorKind::FrameCRCError))
            ),
            "expected FrameCRCError, got {result:?}"
        );
    }

    #[test]
    fn test_read_modbus_single() {
        let mut mock_serial = MockSerial::new();
        let response_data = [0x01, 0x03, 0x02, 0x56, 0x78, 0x87, 0xC6];
        mock_serial.set_read_data(&response_data).unwrap();

        let mut psu: XyPsu<MockSerial, 128> = XyPsu::new(mock_serial, 0x01);

        let value = psu.read_modbus_single(0x20u16).unwrap();
        assert_eq!(value, 0x5678);

        let written_data = psu.interface.written_data();
        assert_eq!(
            written_data,
            &[0x01, 0x03, 0x00, 0x20, 0x00, 0x01, 0x85, 0xC0]
        );
    }

    #[test]
    fn test_read_output_voltage() {
        let mut mock_serial = MockSerial::new();
        let response_data = [0x01, 0x03, 0x02, 0x01, 0xF4, 0xB8, 0x53];
        mock_serial.set_read_data(&response_data).unwrap();

        let mut psu: XyPsu<MockSerial, 128> = XyPsu::new(mock_serial, 0x01);
        assert_eq!(psu.read_modbus_single(XyRegister::VOut).unwrap(), 500);
    }

    #[test]
    fn test_write_output_voltage() {
        let mut mock_serial = MockSerial::new();
        let write_response = [0x01, 0x06, 0x00, 0x00, 0x09, 0x60, 0x8F, 0xB2];
        mock_serial.set_read_data(&write_response).unwrap();

        let mut psu: XyPsu<MockSerial, 128> = XyPsu::new(mock_serial, 0x01);
        assert!(psu.write_modbus_single(XyRegister::VSet, 2400u16).is_ok());
    }

    // --- Regression tests ---

    #[test]
    fn test_read_modbus_single_does_not_overread_past_7_bytes() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&fc03_response(0x01, &[0x5678]));
        // 5-byte initial read + 2-byte remainder = 2 exact reads, zero over-read
        serial.set_max_reads(2);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let value = psu.read_modbus_single(0x20u16).unwrap();
        assert_eq!(value, 0x5678);
        assert_eq!(psu.interface.read_count(), 2);
        assert_eq!(psu.interface.flush_count(), 1);
    }

    #[test]
    fn test_exception_frame_does_not_consume_trailing_buffered_bytes() {
        // Concatenate a 5-byte exception and a 7-byte normal reply in a single RX buffer
        let mut combined: heapless::Vec<u8, 32> = heapless::Vec::new();
        combined
            .extend_from_slice(&exception_response(0x01, 0x03, 0x02))
            .unwrap();
        combined
            .extend_from_slice(&fc03_response(0x01, &[0x4321]))
            .unwrap();

        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&combined);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        // First read gets the exact 5-byte exception without consuming the next frame
        assert!(matches!(
            psu.read_modbus_single(0x99u16),
            Err(Error::ModbusError(rmodbus::ErrorKind::IllegalDataAddress))
        ));
        // Second read cleanly receives the remaining 7-byte response from the same buffer
        assert_eq!(psu.read_modbus_single(0x20u16).unwrap(), 0x4321);
    }

    #[test]
    fn test_read_modbus_single_fragmented_1_byte_at_a_time_and_interrupted() {
        let mut serial = ScriptedSerial::new();
        serial.set_max_chunk(1);
        serial.push_error(MockSerialErrorKind::Interrupted);
        serial.push_bytes(&fc03_response(0x01, &[0x1234]));
        serial.set_max_reads(8);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let value = psu.read_modbus_single(0x20u16).unwrap();
        assert_eq!(value, 0x1234);
        assert_eq!(psu.interface.read_count(), 8);
    }

    #[test]
    fn test_read_modbus_bulk_does_not_overread_past_exact_frame_length() {
        let mut serial = ScriptedSerial::new();
        // 1. get_active_preset (1 reg = 7 bytes)
        serial.push_bytes(&fc03_response(0x01, &[0]));
        // 2. read_modbus_bulk(SLvp, 13) -> 31 bytes
        serial.push_bytes(&fc03_response(
            0x01,
            &[1000, 2000, 500, 100, 1, 30, 100, 0, 200, 0, 80, 0, 90],
        ));
        // 3. get_temperature_unit (1 reg = 7 bytes)
        serial.push_bytes(&fc03_response(0x01, &[0]));
        // Each normal frame takes 2 exact reads (5-byte prefix + exact remainder), zero over-read
        serial.set_max_reads(6);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        psu.set_scaling_factors(ScalingFactors::try_new(10, 10, 100, 10, 10).unwrap());
        let prot = psu.get_protections().unwrap();

        assert_eq!(prot.under_voltage_mv, 10_000);
        assert_eq!(prot.over_voltage_mv, 20_000);
        assert_eq!(prot.over_current_ma, 5_000);
        assert_eq!(prot.over_power_mw, 10_000);
        assert_eq!(prot.over_temperature, Some(Temperature::Celsius(80)));
        assert_eq!(
            prot.external_over_temperature,
            Some(Temperature::Celsius(90))
        );
        assert_eq!(psu.interface.read_count(), 6);
    }

    #[test]
    fn test_write_modbus_bulk_rejects_bad_crc() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&[0x01, 0x10, 0x00, 0x52, 0x00, 0x02, 0x00, 0x00]);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let result = psu.write_modbus_bulk(0x52u16, [100u16, 200u16]);
        assert!(matches!(
            result,
            Err(Error::ModbusError(rmodbus::ErrorKind::FrameCRCError))
        ));
    }

    #[test]
    fn test_write_modbus_bulk_rejects_truncated_6_byte_ack() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&[0x01, 0x10, 0x00, 0x52, 0x00, 0x02]);
        serial.push_error(MockSerialErrorKind::Timeout);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let result = psu.write_modbus_bulk(0x52u16, [100u16, 200u16]);
        assert!(matches!(result, Err(Error::Timeout)));
    }

    #[test]
    fn test_write_modbus_bulk_handles_5_byte_exception_without_panic() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&exception_response(0x01, 0x10, 0x02));
        serial.set_max_reads(1);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let result = psu.write_modbus_bulk(0x52u16, [100u16, 200u16]);
        assert!(matches!(
            result,
            Err(Error::ModbusError(rmodbus::ErrorKind::IllegalDataAddress))
        ));
    }

    #[test]
    fn test_write_modbus_bulk_validates_register_count_and_bounds() {
        let serial = ScriptedSerial::new();
        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);

        assert!(matches!(
            psu.write_modbus_bulk(0x50u16, []),
            Err(Error::InvalidRange)
        ));
        assert!(matches!(
            psu.write_modbus_bulk(0x50u16, [0u16; 124]),
            Err(Error::InvalidRange)
        ));
        assert!(matches!(
            psu.write_modbus_bulk(0xFFFFu16, [1u16, 2u16]),
            Err(Error::InvalidRange)
        ));
        assert!(psu.interface.writes().is_empty());
    }

    #[test]
    fn test_read_modbus_single_handles_5_byte_exception() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&exception_response(0x01, 0x03, 0x02));
        serial.set_max_reads(1);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let result = psu.read_modbus_single(0x99u16);
        assert!(matches!(
            result,
            Err(Error::ModbusError(rmodbus::ErrorKind::IllegalDataAddress))
        ));
    }

    #[test]
    fn test_read_modbus_single_eof_does_not_spin() {
        let mut serial = ScriptedSerial::new();
        serial.push_eof();
        serial.set_max_reads(2);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let result = psu.read_modbus_single(0x20u16);
        assert!(matches!(result, Err(Error::UnexpectedEof)));
        assert_eq!(psu.interface.read_count(), 1);
    }

    #[test]
    fn test_read_modbus_single_propagates_io_other_error_after_partial_bytes() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&[0x01, 0x03, 0x02]);
        serial.push_error(MockSerialErrorKind::SimulatedOther);

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let result = psu.read_modbus_single(0x20u16);
        assert!(
            matches!(result, Err(Error::SerialError(_))),
            "expected SerialError, got {result:?}"
        );
    }

    #[test]
    fn test_get_protections_rejects_short_crc_valid_response() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&fc03_response(0x01, &[0]));
        serial.push_bytes(&fc03_response(0x01, &[1000]));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        psu.set_scaling_factors(ScalingFactors::try_new(10, 10, 100, 10, 10).unwrap());
        let result = psu.get_protections();
        assert!(matches!(result, Err(Error::InvalidResponse)));
    }

    #[test]
    fn test_sleep_state_round_trip() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&fc06_response(0x01, XyRegister::Device as u16, 0));
        serial.push_bytes(&fc03_response(0x01, &[0]));
        serial.push_bytes(&fc03_response(0x01, &[1]));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        psu.set_sleep_state(State::On).unwrap();
        assert_eq!(psu.get_sleep_state().unwrap(), State::On);
        assert_eq!(psu.get_sleep_state().unwrap(), State::Off);
    }

    #[test]
    fn test_get_protection_status_decodes_integer_codes() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&fc03_response(0x01, &[0]));
        serial.push_bytes(&fc03_response(0x01, &[3]));
        serial.push_bytes(&fc03_response(0x01, &[7]));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        assert_eq!(
            psu.get_protection_status().unwrap(),
            ProtectionStatus::Normal
        );
        assert_eq!(
            psu.get_protection_status().unwrap(),
            ProtectionStatus::OverPower
        );
        assert_eq!(
            psu.get_protection_status().unwrap(),
            ProtectionStatus::OverTemperatureInternal
        );
    }

    #[test]
    fn test_unknown_product_model_returns_error_not_panic() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&fc03_response(0x01, &[0xBEEF]));
        serial.push_bytes(&fc03_response(0x01, &[0xBEEF]));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        assert!(matches!(
            psu.get_product_model(),
            Err(Error::UnknownModel(0xBEEF))
        ));
        assert!(matches!(
            psu.read_output_voltage_mv(),
            Err(Error::ScalingNotAvailable)
        ));
    }

    #[test]
    fn test_set_slave_address_and_try_new_validate_range_without_panic() {
        assert!(matches!(
            XyPsu::<ScriptedSerial, 128>::try_new(ScriptedSerial::new(), 0),
            Err(Error::InvalidRange)
        ));
        assert!(matches!(
            XyPsu::<ScriptedSerial, 128>::try_new(ScriptedSerial::new(), 248),
            Err(Error::InvalidRange)
        ));

        let mut psu = XyPsu::<ScriptedSerial, 128>::try_new(ScriptedSerial::new(), 1).unwrap();
        assert!(matches!(psu.set_slave_address(0), Err(Error::InvalidRange)));
        assert!(matches!(
            psu.set_slave_address(248),
            Err(Error::InvalidRange)
        ));
        assert!(psu.interface.writes().is_empty());
    }

    #[test]
    fn test_set_output_voltage_rejects_u16_overflow() {
        let serial = ScriptedSerial::new();
        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        psu.set_scaling_factors(ScalingFactors::try_new(10, 10, 100, 10, 10).unwrap());

        assert!(matches!(
            psu.set_output_voltage_mv(655_360),
            Err(Error::IntTooBig)
        ));
        assert!(psu.interface.writes().is_empty());
    }

    #[test]
    fn test_set_protections_only_writes_protection_registers() {
        let mut serial = ScriptedSerial::new();
        // 1. get_active_preset -> Group 2 (literal base 0x70, SLvp = 0x72, SEtp = 0x7E)
        serial.push_bytes(&fc03_response(0x01, &[2]));
        // 2. get_temperature_unit -> Celsius
        serial.push_bytes(&fc03_response(0x01, &[0]));
        // 3. write_modbus_bulk(0x0072, 11 registers: SLvp..=SOtp)
        serial.push_bytes(&fc16_response(0x01, 0x0072, 11));
        // 4. write_modbus_single(0x007E, 65) for SEtp
        serial.push_bytes(&fc06_response(0x01, 0x007E, 65));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        psu.set_scaling_factors(ScalingFactors::try_new(10, 10, 100, 10, 10).unwrap());

        let config = ProtectionConfig {
            under_voltage_mv: 10_000,
            over_voltage_mv: 20_000,
            over_current_ma: 5_000,
            over_power_mw: 100_000,
            over_time: Duration::<u32, 1, 1>::hours(1) + Duration::<u32, 1, 1>::minutes(30),
            over_capacity_mah: 10_000,
            over_energy_mwh: 0x0012_3450,
            over_temperature: Some(Temperature::Celsius(80)),
            external_over_temperature: Some(Temperature::Celsius(65)),
        };

        psu.set_protections(config).unwrap();

        let writes = psu.interface.writes();
        // 2 reads (active preset, temp unit) + 1 bulk write (SLvp..=SOtp) + 1 single write (SEtp)
        assert_eq!(writes.len(), 4);

        // Verify literal FC16 header + all 11 encoded register words (22 bytes)
        let bulk_write = &writes[2];
        assert_eq!(bulk_write[0], 0x01); // unit ID
        assert_eq!(bulk_write[1], 0x10); // FC16
        assert_eq!(u16::from_be_bytes([bulk_write[2], bulk_write[3]]), 0x0072);
        assert_eq!(u16::from_be_bytes([bulk_write[4], bulk_write[5]]), 11);
        assert_eq!(bulk_write[6], 22); // byte count = 11 * 2

        let raw_owh = 0x0012_3450u32 / 10;
        let expected_words: [u16; 11] = [
            1_000,                  // SLvp (10_000 / 10)
            2_000,                  // SOvp (20_000 / 10)
            500,                    // SOcp (5_000 / 10)
            1_000,                  // SOpp (100_000 / 100)
            1,                      // SOhpH
            30,                     // SoHpM
            1_000,                  // SOahL (10_000 / 10)
            0,                      // SOahH
            raw_owh as u16,         // SOwhL
            (raw_owh >> 16) as u16, // SOwhH
            80,                     // SOtp
        ];
        for (i, &expected_word) in expected_words.iter().enumerate() {
            let actual = u16::from_be_bytes([bulk_write[7 + i * 2], bulk_write[8 + i * 2]]);
            assert_eq!(actual, expected_word, "mismatch at protection word {i}");
        }

        // Verify literal FC06 write to SEtp (0x007E) = 65
        let etp_write = &writes[3];
        assert_eq!(etp_write[1], 0x06);
        assert_eq!(u16::from_be_bytes([etp_write[2], etp_write[3]]), 0x007E);
        assert_eq!(u16::from_be_bytes([etp_write[4], etp_write[5]]), 65);
    }

    #[test]
    fn test_set_protections_propagates_second_transaction_failure() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&fc03_response(0x01, &[0])); // Group 0
        serial.push_bytes(&fc03_response(0x01, &[0])); // Celsius
        serial.push_bytes(&fc16_response(0x01, 0x0052, 11)); // SLvp..=SOtp succeeds
        serial.push_bytes(&exception_response(0x01, 0x06, 0x02)); // SEtp fails

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        psu.set_scaling_factors(ScalingFactors::try_new(10, 10, 100, 10, 10).unwrap());

        let result = psu.set_protections(ProtectionConfig {
            over_power_mw: 100_000,
            ..Default::default()
        });
        assert!(matches!(
            result,
            Err(Error::ModbusError(rmodbus::ErrorKind::IllegalDataAddress))
        ));
        assert_eq!(psu.interface.writes().len(), 4);
    }

    #[test]
    fn test_read_energy_and_capacity_are_atomic_and_scaled() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&fc03_response(0x01, &[0x0002, 0x0001]));
        serial.push_bytes(&fc03_response(0x01, &[0x0100, 0x0000]));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        psu.set_scaling_factors(
            ScalingFactors::try_new(10, 10, 1000, 10, 100)
                .unwrap()
                .with_measurement_divisors(100, 2, 5)
                .unwrap(),
        );

        assert_eq!(psu.read_energy_mwh().unwrap(), 65_538 * 5);
        assert_eq!(psu.read_capacity_mah().unwrap(), 256 * 2);

        let writes = psu.interface.writes();
        assert_eq!(writes.len(), 2);
        // Verify exact requested addresses and counts: WhLow = 0x0008 (2 regs), AhLow = 0x0006 (2 regs)
        assert_eq!(writes[0][1], 0x03);
        assert_eq!(u16::from_be_bytes([writes[0][2], writes[0][3]]), 0x0008);
        assert_eq!(u16::from_be_bytes([writes[0][4], writes[0][5]]), 2);

        assert_eq!(writes[1][1], 0x03);
        assert_eq!(u16::from_be_bytes([writes[1][2], writes[1][3]]), 0x0006);
        assert_eq!(u16::from_be_bytes([writes[1][4], writes[1][5]]), 2);
    }

    #[test]
    fn test_read_power_uses_measured_divisor_separately_from_protection() {
        let mut serial = ScriptedSerial::new();
        // Live POWER register (0x0004) = 250 -> on XY3607F (10 mW/LSB) = 2_500 mW
        serial.push_bytes(&fc03_response(0x01, &[250]));
        // Live WH registers (0x0008..0x0009) = 1234 -> on XY3607F (1 mWh/LSB) = 1_234 mWh
        serial.push_bytes(&fc03_response(0x01, &[1234, 0]));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        psu.set_scaling_factors(ProductModel::XY3607F.scaling_factors().unwrap());

        assert_eq!(psu.read_power_mw().unwrap(), 2_500);
        assert_eq!(psu.read_energy_mwh().unwrap(), 1_234);

        let writes = psu.interface.writes();
        assert_eq!(u16::from_be_bytes([writes[0][2], writes[0][3]]), 0x0004);
        assert_eq!(u16::from_be_bytes([writes[1][2], writes[1][3]]), 0x0008);
    }

    #[test]
    fn test_read_output_time_is_atomic_bulk_read() {
        let mut serial = ScriptedSerial::new();
        serial.push_bytes(&fc03_response(0x01, &[2, 15, 45]));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        let dur = psu.read_output_time().unwrap();
        assert_eq!(dur.to_secs(), 2 * 3600 + 15 * 60 + 45);

        let writes = psu.interface.writes();
        assert_eq!(writes.len(), 1);
        // Verify OutH = 0x000A, count = 3
        assert_eq!(writes[0][1], 0x03);
        assert_eq!(u16::from_be_bytes([writes[0][2], writes[0][3]]), 0x000A);
        assert_eq!(u16::from_be_bytes([writes[0][4], writes[0][5]]), 3);
    }

    #[test]
    fn test_write_partial_with_interrupted_and_flush_retry() {
        let mut serial = ScriptedSerial::new();
        // Write 3 bytes, get Interrupted, then write remaining 5 bytes without duplicating prefix
        serial.push_write_action(WriteAction::Partial(3));
        serial.push_write_action(WriteAction::Error(MockSerialErrorKind::Interrupted));
        serial.push_flush_action(FlushAction::Error(MockSerialErrorKind::Interrupted));
        serial.push_flush_action(FlushAction::Ok);
        serial.push_bytes(&fc03_response(0x01, &[0x5678]));

        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        assert_eq!(psu.read_modbus_single(0x20u16).unwrap(), 0x5678);

        let writes = psu.interface.writes();
        assert_eq!(writes.len(), 1);
        assert_eq!(
            writes[0].as_slice(),
            &[0x01, 0x03, 0x00, 0x20, 0x00, 0x01, 0x85, 0xC0]
        );
        assert_eq!(psu.interface.flush_count(), 2);
    }

    #[test]
    fn test_write_and_flush_timeouts_return_timeout_error() {
        let mut serial = ScriptedSerial::new();
        serial.push_write_action(WriteAction::Error(MockSerialErrorKind::Timeout));
        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        assert!(matches!(
            psu.read_modbus_single(0x20u16),
            Err(Error::Timeout)
        ));

        let mut serial = ScriptedSerial::new();
        serial.push_flush_action(FlushAction::Error(MockSerialErrorKind::Timeout));
        let mut psu: XyPsu<ScriptedSerial, 128> = XyPsu::new(serial, 0x01);
        assert!(matches!(
            psu.read_modbus_single(0x20u16),
            Err(Error::Timeout)
        ));
    }
}
