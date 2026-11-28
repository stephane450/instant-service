/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! Interprète les adresses objet/propriété BACnet et convertit les valeurs
//! applicatives en mesures scalaires reconnues par le noyau d'acquisition.

use super::MAX_INSTANCE;
use crate::acquisition::{driver::AddressError, model::FieldValue};
use chrono::Timelike;
use rustbac_client::ClientDataValue;
use rustbac_core::types::{ObjectId, ObjectType, PropertyId};

pub(super) const PROPERTY_LIST: PropertyId = PropertyId::from_u32(371);

// Standard names missing from rustbac 0.4.1, including its mismatched IDs 56 and 78.
const PROPERTY_NAMES: &[(u32, &str)] = &[
    (9, "all-writes-successful"),
    (10, "apdu-segment-timeout"),
    (15, "change-of-state-count"),
    (21, "controlled-variable-value"),
    (24, "daylight-savings-status"),
    (29, "description-of-halt"),
    (31, "device-type"),
    (33, "elapsed-active-time"),
    (37, "event-type"),
    (40, "feedback-value"),
    (41, "file-access-method"),
    (42, "file-size"),
    (43, "file-type"),
    (47, "in-process"),
    (48, "instance-of"),
    (54, "list-of-object-property-references"),
    (56, "local-date"),
    (57, "local-time"),
    (58, "location"),
    (74, "number-of-states"),
    (78, "object-property-reference"),
    (84, "polarity"),
    (88, "priority-for-writing"),
    (90, "program-change"),
    (91, "program-location"),
    (92, "program-state"),
    (96, "protocol-object-types-supported"),
    (97, "protocol-services-supported"),
    (99, "read-only"),
    (100, "reason-for-halt"),
    (108, "setpoint"),
    (110, "state-text"),
    (119, "utc-offset"),
    (120, "vendor-identifier"),
    (124, "attempted-samples"),
    (125, "average-value"),
    (135, "maximum-value"),
    (136, "minimum-value"),
    (137, "notification-threshold"),
    (144, "stop-when-full"),
    (146, "valid-samples"),
    (156, "direct-reading"),
    (160, "mode"),
    (163, "silenced"),
    (164, "tracking-value"),
    (167, "max-segments-accepted"),
    (168, "profile-name"),
    (177, "count"),
    (186, "pulse-rate"),
    (197, "logging-type"),
    (208, "node-type"),
    (222, "state-description"),
    (226, "door-alarm-state"),
    (231, "door-status"),
    (233, "lock-status"),
    (235, "secured-status"),
    (342, "bit-mask"),
    (344, "is-utc"),
    (353, "event-detection-enable"),
    (366, "channel-number"),
    (370, "write-status"),
    (371, "property-list"),
    (372, "serial-number"),
    (379, "instantaneous-power"),
    (384, "power"),
    (397, "timer-running"),
    (398, "timer-state"),
    (400, "ip-address"),
    (412, "bacnet-ip-udp-port"),
    (420, "link-speed"),
    (423, "mac-address"),
    (424, "network-interface-name"),
    (425, "network-number"),
    (427, "network-type"),
    (431, "current-command-priority"),
];

// Standard object types represented numerically by rustbac 0.4.1.
const OBJECT_NAMES: &[(u16, &str)] = &[
    (28, "load-control"),
    (31, "timer"),
    (32, "access-credential"),
    (33, "access-point"),
    (34, "access-rights"),
    (35, "access-user"),
    (36, "access-zone"),
    (37, "credential-data-input"),
    (38, "network-security"),
    (39, "bitstring-value"),
    (40, "characterstring-value"),
    (41, "date-pattern-value"),
    (42, "date-value"),
    (43, "datetime-pattern-value"),
    (44, "datetime-value"),
    (45, "integer-value"),
    (46, "large-analog-value"),
    (47, "octetstring-value"),
    (48, "positive-integer-value"),
    (49, "time-pattern-value"),
    (50, "time-value"),
    (51, "notification-forwarder"),
    (52, "alert-enrollment"),
    (53, "channel"),
    (54, "lighting-output"),
    (55, "binary-lighting-output"),
    (56, "network-port"),
    (57, "elevator-group"),
    (58, "escalator"),
    (59, "lift"),
    (60, "staging"),
    (61, "audit-log"),
    (62, "audit-reporter"),
    (63, "color"),
    (64, "color-temperature"),
];

pub(super) fn property_name(property: PropertyId) -> String {
    let id = property.to_u32();
    if let Some((_, name)) = PROPERTY_NAMES.iter().find(|(number, _)| *number == id) {
        return (*name).to_owned();
    }
    match property {
        PropertyId::Proprietary(_) => id.to_string(),
        _ => property.to_string(),
    }
}

fn parse_property(name: &str) -> Option<PropertyId> {
    PROPERTY_NAMES
        .iter()
        .find(|(_, candidate)| *candidate == name)
        .map(|(number, _)| PropertyId::from_u32(*number))
        .or_else(|| PropertyId::from_name(name))
        .or_else(|| name.parse().ok().map(PropertyId::from_u32))
}

pub(super) fn parse_object(text: &str) -> Result<ObjectId, AddressError> {
    let invalid = || AddressError(format!("Objet BACnet invalide : {text}"));
    let (kind, instance) = text.split_once(':').ok_or_else(invalid)?;
    let kind = ObjectType::from_name(kind)
        .or_else(|| {
            OBJECT_NAMES
                .iter()
                .find(|(_, name)| *name == kind)
                .map(|(number, _)| ObjectType::from_u16(*number))
        })
        .or_else(|| {
            let kind: u16 = kind.strip_prefix("proprietary-")?.parse().ok()?;
            (kind <= 1023).then(|| ObjectType::from_u16(kind))
        })
        .ok_or_else(invalid)?;
    let instance: u32 = instance.parse().map_err(|_| invalid())?;
    if instance > MAX_INSTANCE {
        return Err(invalid());
    }
    Ok(ObjectId::new(kind, instance))
}

pub(super) fn object_name(object: ObjectId) -> String {
    let kind = object.object_type();
    if let Some((_, name)) = OBJECT_NAMES
        .iter()
        .find(|(number, _)| *number == kind.to_u16())
    {
        return format!("{name}:{}", object.instance());
    }
    format!("{kind}:{}", object.instance())
}

#[derive(Clone, Copy)]
pub(super) enum Address {
    Schedule(ObjectId),
    Property(PropertyPoint),
}

impl Address {
    pub(super) fn parse(text: &str) -> Result<Self, AddressError> {
        if let Some((object, property)) = text.split_once('/') {
            let object = parse_object(object)?;
            let property = parse_property(property).ok_or_else(|| {
                AddressError(format!(
                    "Propriété BACnet inconnue : {property}. Utilisez un nom reconnu ou un numéro."
                ))
            })?;
            return Ok(Self::Property(PropertyPoint { object, property }));
        }
        let object = parse_object(text)?;
        if object.object_type() == ObjectType::Schedule {
            return Ok(Self::Schedule(object));
        }
        Err(AddressError(format!(
            "Propriété BACnet requise : {text}/present-value par exemple."
        )))
    }
}

#[derive(Clone, Copy)]
pub(super) struct PropertyPoint {
    pub object: ObjectId,
    pub property: PropertyId,
}

impl PropertyPoint {
    pub(super) fn address(self) -> String {
        format!(
            "{}/{}",
            object_name(self.object),
            property_name(self.property)
        )
    }

    pub(super) fn decode(self, value: ClientDataValue) -> Result<FieldValue, String> {
        use ClientDataValue as Data;
        use ObjectType::*;
        let kind = self.object.object_type();
        let binary_value = matches!(kind, BinaryInput | BinaryOutput | BinaryValue)
            && matches!(
                self.property,
                PropertyId::PresentValue | PropertyId::RelinquishDefault
            );

        match value {
            Data::Boolean(value) => Ok(FieldValue::Boolean(value)),
            Data::Enumerated(value @ 0..=1) if binary_value => Ok(FieldValue::Boolean(value == 1)),
            Data::Enumerated(_) if binary_value => Err("Valeur binaire BACnet invalide".into()),
            Data::Enumerated(value) | Data::Unsigned(value) => {
                Ok(FieldValue::Integer(i64::from(value)))
            }
            Data::Signed(value) => Ok(FieldValue::Integer(i64::from(value))),
            Data::Real(value) if value.is_finite() => Ok(FieldValue::Float(f64::from(value))),
            Data::Double(value) if value.is_finite() => Ok(FieldValue::Float(value)),
            Data::CharacterString(value) => Ok(FieldValue::String(value)),
            Data::ObjectId(value) => Ok(FieldValue::String(object_name(value))),
            Data::BitString {
                unused_bits: 4,
                data,
            } if self.property == PropertyId::StatusFlags && data.len() == 1 => {
                // BACnet envoie le premier drapeau en bit de poids fort.
                Ok(FieldValue::Integer(i64::from(
                    data[0].reverse_bits() & 0x0f,
                )))
            }
            Data::BitString { unused_bits, data }
                if self.property != PropertyId::StatusFlags && unused_bits < 8 =>
            {
                let bit_count = (data.len() * 8)
                    .checked_sub(usize::from(unused_bits))
                    .ok_or_else(|| format!("BitString BACnet invalide : {}", self.address()))?;
                let bits = (0..bit_count)
                    .map(|index| {
                        if data[index / 8] & (0x80 >> (index % 8)) == 0 {
                            '0'
                        } else {
                            '1'
                        }
                    })
                    .collect();
                Ok(FieldValue::String(bits))
            }
            Data::OctetString(data) => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                let text = data
                    .into_iter()
                    .flat_map(|byte| [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 15)]])
                    .map(char::from)
                    .collect();
                Ok(FieldValue::String(text))
            }
            Data::Date(date) if date.year_since_1900 != 255 => chrono::NaiveDate::from_ymd_opt(
                1900 + i32::from(date.year_since_1900),
                u32::from(date.month),
                u32::from(date.day),
            )
            .map(|date| FieldValue::String(date.to_string()))
            .ok_or_else(|| format!("Date BACnet non concrète : {}", self.address())),
            Data::Time(time) => chrono::NaiveTime::from_hms_milli_opt(
                u32::from(time.hour),
                u32::from(time.minute),
                u32::from(time.second),
                u32::from(time.hundredths) * 10,
            )
            .filter(|_| time.hundredths < 100)
            .map(|time| {
                FieldValue::String(format!(
                    "{}.{:02}",
                    time.format("%H:%M:%S"),
                    time.nanosecond() / 10_000_000
                ))
            })
            .ok_or_else(|| format!("Heure BACnet non concrète : {}", self.address())),
            _ => Err(format!("Valeur BACnet non mappable : {}", self.address())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustbac_core::types::{Date, Time};

    fn point(address: &str) -> PropertyPoint {
        match Address::parse(address).unwrap() {
            Address::Property(point) => point,
            Address::Schedule(_) => panic!("A property address is required"),
        }
    }

    #[test]
    fn acquisition_bacnet_standard_address_aliases() {
        for (address, object_type, property_id) in [
            ("device:1/local-date", 8, 56),
            ("device:1/location", 8, 58),
            ("schedule:1/list-of-object-property-references", 17, 54),
            ("loop:1/object-property-reference", 12, 78),
            ("network-port:1/ip-address", 56, 400),
        ] {
            let parsed = point(address);
            assert_eq!(parsed.object.object_type().to_u16(), object_type);
            assert_eq!(parsed.property.to_u32(), property_id);
            assert_eq!(parsed.address(), address);
        }
        assert_eq!(
            point("proprietary-56:1/400").address(),
            "network-port:1/ip-address"
        );
    }

    #[test]
    fn acquisition_bacnet_additional_scalar_values() {
        let cases = [
            (
                "device:1/local-date",
                ClientDataValue::Date(Date {
                    year_since_1900: 124,
                    month: 2,
                    day: 29,
                    weekday: 4,
                }),
                "2024-02-29",
            ),
            (
                "device:1/local-time",
                ClientDataValue::Time(Time {
                    hour: 12,
                    minute: 34,
                    second: 56,
                    hundredths: 7,
                }),
                "12:34:56.07",
            ),
            (
                "device:1/protocol-services-supported",
                ClientDataValue::BitString {
                    unused_bits: 7,
                    data: vec![0x81, 0x80],
                },
                "100000011",
            ),
            (
                "network-port:1/ip-address",
                ClientDataValue::OctetString(vec![192, 168, 0, 1]),
                "c0a80001",
            ),
        ];
        for (address, value, expected) in cases {
            assert!(
                matches!(point(address).decode(value), Ok(FieldValue::String(text)) if text == expected)
            );
        }
        let wildcard = ClientDataValue::Time(Time {
            hour: 255,
            minute: 0,
            second: 0,
            hundredths: 0,
        });
        assert!(point("time-pattern-value:1/present-value")
            .decode(wildcard)
            .is_err());
    }
}
