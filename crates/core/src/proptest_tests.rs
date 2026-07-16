//! Property-based тесты для core (WAL, сериализация)

#[cfg(test)]
#[allow(clippy::module_inception)]
mod proptest_tests {
    use crate::serialization::{CompressionLevel, SerializationFormat, Serializer};
    use crate::wal::{WALEntry, WALOperation};
    use bincode::Options;
    use proptest::prelude::*;

    fn wal_operation_strategy() -> impl Strategy<Value = WALOperation> {
        prop_oneof![
            (prop::collection::vec(any::<u8>(), 0..32), prop::collection::vec(any::<u8>(), 0..64))
                .prop_map(|(key, value)| WALOperation::Write { key, value }),
            prop::collection::vec(any::<u8>(), 0..32)
                .prop_map(|key| WALOperation::Delete { key }),
            any::<u64>().prop_map(|transaction_id| WALOperation::Commit { transaction_id }),
            any::<u64>().prop_map(|transaction_id| WALOperation::Abort { transaction_id }),
        ]
    }

    proptest! {
        #[test]
        fn prop_wal_entry_bincode_round_trip(
            sequence in 1u64..1_000_000,
            operation in wal_operation_strategy()
        ) {
            let entry = WALEntry::new(sequence, operation);
            prop_assert!(entry.verify_checksum());

            let config = bincode::DefaultOptions::new();
            let bytes = config.serialize(&entry).expect("serialize WAL entry");
            let decoded: WALEntry = config.deserialize(&bytes).expect("deserialize WAL entry");

            prop_assert_eq!(entry.sequence, decoded.sequence);
            prop_assert_eq!(entry.timestamp, decoded.timestamp);
            prop_assert_eq!(format!("{:?}", entry.operation), format!("{:?}", decoded.operation));
            prop_assert!(decoded.verify_checksum());
        }

        #[test]
        fn prop_serializer_binary_round_trip(
            id in any::<u64>(),
            name in ".{0,64}",
            payload in prop::collection::vec(any::<u8>(), 0..128)
        ) {
            #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
            struct Payload {
                id: u64,
                name: String,
                payload: Vec<u8>,
            }

            let data = Payload { id, name, payload };
            let serializer = Serializer::new(SerializationFormat::Binary);
            let bytes = serializer.serialize(&data).expect("serialize");
            let decoded: Payload = serializer.deserialize(&bytes).expect("deserialize");
            prop_assert_eq!(data, decoded);
        }

        #[test]
        fn prop_serializer_zstd_round_trip(
            id in any::<u32>(),
            text in ".{0,128}"
        ) {
            #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
            struct TextBlob {
                id: u32,
                text: String,
            }

            let data = TextBlob { id, text };
            let serializer = Serializer::with_compression(
                SerializationFormat::BinaryZstd,
                CompressionLevel::Fast,
            );
            let bytes = serializer.serialize(&data).expect("serialize");
            let decoded: TextBlob = serializer.deserialize(&bytes).expect("deserialize");
            prop_assert_eq!(data, decoded);
        }
    }
}
