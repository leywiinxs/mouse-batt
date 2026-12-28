//! Lectura 100% user-mode y solo consulta de batería para ATK 8k dongle-L1 (VID_373B:PID_1155).
//! - Abre exclusivamente la interfaz vendor MI_03 (0xFF05:0x0001), nunca la interfaz 8K del mouse (MI_01).
//! - Envía únicamente el comando documentado de lectura de batería (0x07), lee respuesta y cierra el handle.

use hidapi::HidApi;

const TARGET_VID: u16 = 0x373B;
const TARGET_PID: u16 = 0x1155;
const ATK_USAGE_PAGE: u16 = 0xFF05;
const ATK_USAGE: u16 = 0x0001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryStatus {
    /// Mouse despierto con lectura real confirmada (0..=100%).
    Awake(u8),
    /// Dongle conectado, pero mouse en suspensión / sin enlace RF.
    Sleeping,
    /// Dongle desconectado o interfaz 0xFF05 no presente.
    DongleDisconnected,
}

/// Realiza una única lectura puntual abriendo y cerrando la interfaz 0xFF05:0x0001
/// para no retener handles ni interferir jamás con el polling 8K del mouse.
pub fn query_battery() -> BatteryStatus {
    let Ok(api) = HidApi::new() else {
        return BatteryStatus::DongleDisconnected;
    };

    let target = api.device_list().find(|d| {
        d.vendor_id() == TARGET_VID
            && d.product_id() == TARGET_PID
            && d.usage_page() == ATK_USAGE_PAGE
            && d.usage() == ATK_USAGE
    });

    let Some(info) = target else {
        return BatteryStatus::DongleDisconnected;
    };

    let Ok(dev) = info.open_device(&api) else {
        return BatteryStatus::DongleDisconnected;
    };

    // Paquete documentado de SOLO LECTURA de batería (ATK BitMouse, Report ID 0x08, cmd 0x07).
    let mut req = [0u8; 64];
    req[0] = 0x08;
    req[1] = 0x7D;
    req[2] = 0x72;
    req[3] = 0x02;
    req[4] = 0x00;
    req[5] = 0x01;
    req[6] = 0x07;
    req[7] = 0x01;

    if dev.write(&req).is_err() {
        return BatteryStatus::Sleeping;
    }

    let mut resp = [0u8; 64];
    for _ in 0..2 {
        match dev.read_timeout(&mut resp, 350) {
            Ok(n) if n >= 8 && resp[1] == 0x72 && resp[5] == 0x07 => {
                if resp[2] == 0x00 && resp[7] <= 100 {
                    return BatteryStatus::Awake(resp[7]);
                } else {
                    return BatteryStatus::Sleeping;
                }
            }
            Ok(0) => continue,
            _ => break,
        }
    }

    BatteryStatus::Sleeping
}
