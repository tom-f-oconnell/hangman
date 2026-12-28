// Copyright 2023 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

extern crate alloc;

use super::gatt_types::{CalibrationCurve, ControlOpcode, DataOpcode, DataPoint};
use super::{dfu, MeasureChannel};
use crate::{battery_voltage, nonvolatile::SharedFlash, weight};
use alloc::boxed::Box;
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, Timer};
use nrf_softdevice::ble::gatt_server::NotifyValueError;
use nrf_softdevice::ble::Connection;
use nrf_softdevice::Softdevice;
use once_cell::sync::OnceCell;

#[nrf_softdevice::gatt_server]
struct Server {
    progressor: ProgressorService,
    dfu: DfuService,
}

impl Server {
    fn get() -> &'static Self {
        GATT_SERVER.get().expect("GATT_SERVER to be initialized")
    }
}

#[nrf_softdevice::gatt_service(uuid = "7e4e1701-1ea6-40c9-9dcc-13d34ffead57")]
struct ProgressorService {
    #[characteristic(uuid = "7e4e1702-1ea6-40c9-9dcc-13d34ffead57", notify)]
    data: DataPoint,

    #[characteristic(
        uuid = "7e4e1703-1ea6-40c9-9dcc-13d34ffead57",
        write,
        write_without_response
    )]
    control: ControlOpcode,
}

/// Nordic's Secure DFU service
#[nrf_softdevice::gatt_service(uuid = "FE59")]
struct DfuService {
    #[characteristic(uuid = "8EC90001-F315-4F60-9FB8-838830DAEA50", write, notify)]
    control: dfu::ControlPayload,

    #[characteristic(uuid = "8EC90002-F315-4F60-9FB8-838830DAEA50", write_without_response)]
    packet: dfu::PacketPayload,
}

static GATT_SERVER: OnceCell<Server> = OnceCell::new();

pub(crate) fn init(sd: &mut Softdevice) -> Result<(), ()> {
    GATT_SERVER.set(Server::new(sd).unwrap()).map_err(|_| ())
}

fn notify_data(data: DataOpcode, connection: &Connection) -> Result<(), NotifyValueError> {
    Server::get()
        .progressor
        .data_notify(connection, &data.into())
}

pub(super) fn notify_dfu(
    response: &dfu::ControlPayload,
    connection: &Connection,
) -> Result<(), NotifyValueError> {
    Server::get().dfu.control_notify(connection, response)
}

/// Test function for sending out raw notifications
#[cfg(test)]
fn raw_notify_data(
    opcode: u8,
    raw_payload: &[u8],
    connection: &Connection,
) -> Result<(), NotifyValueError> {
    use super::gatt_types::DATA_PAYLOAD_SIZE;
    assert!(raw_payload.len() <= DATA_PAYLOAD_SIZE);
    let mut payload = [0; DATA_PAYLOAD_SIZE];
    payload[0..raw_payload.len()].copy_from_slice(raw_payload);

    let data = DataPoint::from_parts(opcode, raw_payload.len().try_into().unwrap(), payload);
    Server::get().progressor.data_notify(connection, &data)
}

fn on_control_message(message: ControlOpcode, conn: &Connection, measure_ch: &MeasureChannel) {
    if message.is_known_opcode() {
        defmt::info!("ProgressorService.ControlWrite: {}", message);
    } else {
        defmt::warn!("ProgressorService.ControlWrite: {}", message);
    }
    match message {
        ControlOpcode::Tare => {
            if measure_ch.try_send(weight::Command::Tare).is_err() {
                defmt::error!("Failed to send Tare");
            }
        }
        ControlOpcode::StartMeasurement => {
            let notify_cb = Box::new({
                let conn = conn.clone();
                move |duration_since_start: Duration, measurement: f32| {
                    if notify_data(
                        DataOpcode::Weight(measurement, duration_since_start.as_micros() as u32),
                        &conn,
                    )
                    .is_err()
                    {
                        defmt::error!("Notify failed");
                    }
                }
            });
            if measure_ch
                .try_send(weight::Command::StartSampling(weight::SampleType::Tared(
                    Some(notify_cb),
                )))
                .is_err()
            {
                defmt::error!("Failed to send StartSampling");
            }
        }
        ControlOpcode::StopMeasurement => {
            if measure_ch.try_send(weight::Command::StopSampling).is_err() {
                defmt::error!("Failed to send StopSampling");
            }
        }
        ControlOpcode::SampleBattery => {
            let battery_voltage_mv =
                battery_voltage::get_startup_reading().expect("Battery to have been sampled");
            if notify_data(DataOpcode::BatteryVoltage(battery_voltage_mv), conn).is_err() {
                defmt::error!("Battery voltage response failed to send");
            }
        }
        ControlOpcode::GetAppVersion => {
            if notify_data(
                DataOpcode::AppVersion(env!("DEVICE_VERSION_NUMBER").as_bytes()),
                conn,
            )
            .is_err()
            {
                defmt::error!("Response to GetAppVersion failed");
            };
        }
        ControlOpcode::GetProgressorID => {
            if notify_data(
                DataOpcode::ProgressorId(env!("DEVICE_ID").parse().unwrap()),
                conn,
            )
            .is_err()
            {
                defmt::error!("Response to GetProgressorID failed");
            };
        }
        ControlOpcode::Shutdown => {
            // no-op. The peer should disconnect, which sends us to system oFF.
        }
        ControlOpcode::AddCalibrationPoint(known_weight) => {
            if measure_ch
                .try_send(weight::Command::AddCalibrationPoint(known_weight))
                .is_err()
            {
                defmt::error!("Failed to send AddCalibrationPoint");
            }
        }
        ControlOpcode::SaveCalibration => {
            if measure_ch
                .try_send(weight::Command::SaveCalibration)
                .is_err()
            {
                defmt::error!("Failed to send SaveCalibration");
            }
        }
        ControlOpcode::GetCalibrationCurve => {
            // The calibration curve is passed in via environment variable as a string of
            // hex-encoded bytes for convenience. Cache the decoded bytes.
            static CALIBRATION_CURVE: OnceCell<CalibrationCurve> = OnceCell::new();
            let curve = CALIBRATION_CURVE.get_or_init(|| {
                let mut buffer: CalibrationCurve = CalibrationCurve::default();
                let Ok(_) = hex::decode_to_slice(
                    env!("CALIBRATION_CURVE").as_bytes(),
                    buffer.as_mut_slice(),
                ) else {
                    defmt::panic!("Invalid hex string provided for calibration curve");
                };
                buffer
            });
            if notify_data(DataOpcode::CalibrationCurve(*curve), conn).is_err() {
                defmt::error!("Failed to notify calibration curve");
            }
        }
        _ => defmt::warn!("Unsupported control opcode: {}", message),
    }
}

/// Run gatt server until there is a disconnect
///
/// Returns true if a firmware update was received and is ready to be installed by resetting.
pub(crate) async fn run(
    conn: &Connection,
    measure_ch: &MeasureChannel,
    flash: &'static SharedFlash,
    dfu_ch: &dfu::MessageChannel,
) -> bool {
    let server = Server::get();
    let low_power_signal = Signal::<NoopRawMutex, ()>::new();
    let mut low_power_notified = false;
    let disconnected_signal = Signal::<NoopRawMutex, ()>::new();

    let mut is_battery_low = || {
        if !battery_voltage::is_low() {
            return false;
        }
        if !low_power_notified {
            low_power_notified = true;
            defmt::error!("Low battery warning");
            if notify_data(DataOpcode::LowPowerWarning, conn).is_err() {
                defmt::error!("Failed to notify low power warning");
            }
            low_power_signal.signal(());
        }
        true
    };

    let server_fut = nrf_softdevice::ble::gatt_server::run(conn, server, |e| match e {
        ServerEvent::Progressor(e) => match e {
            ProgressorServiceEvent::ControlWrite(value) => {
                if !is_battery_low() {
                    on_control_message(value, conn, measure_ch);
                }
            }
            ProgressorServiceEvent::DataCccdWrite { notifications } => {
                defmt::debug!("DataCccdWrite: {}", notifications);
            }
        },
        ServerEvent::Dfu(e) => {
            let message = match e {
                DfuServiceEvent::ControlWrite(value) => dfu::Message::Control(value),
                DfuServiceEvent::PacketWrite(value) => dfu::Message::Packet(value),
                DfuServiceEvent::ControlCccdWrite { notifications } => {
                    defmt::debug!("ControlCccdWrite: {}", notifications);
                    return;
                }
            };
            if !is_battery_low() && dfu_ch.try_send(message).is_err() {
                // The update can't succeed with a missing message, so let the peer know right away
                defmt::error!("Failed to send DFU message");
                if conn.disconnect().is_err() {
                    defmt::error!("Failed to disconnect");
                }
            }
        }
    });

    let disconnect_fut = async {
        low_power_signal.wait().await;
        // Allow queued LowPowerWarning notification time to flush before disconnecting.
        Timer::after(Duration::from_millis(200)).await;
        if conn.disconnect().is_err() {
            defmt::error!("Failed to disconnect");
        }
        core::future::pending::<()>().await;
    };

    let connection_fut = async {
        embassy_futures::select::select(server_fut, disconnect_fut).await;
        disconnected_signal.signal(());
    };

    // Flash operations can't be cancelled, so DFU needs to be told about the disconnect rather than
    // be dropped.
    let dfu_fut = dfu::run(conn, flash, dfu_ch, &disconnected_signal);
    let ((), update_ready) = embassy_futures::join::join(connection_fut, dfu_fut).await;
    update_ready
}
