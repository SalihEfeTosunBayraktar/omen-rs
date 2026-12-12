#[cfg(windows)]
mod windows_variant_tests {
    use omen_rs::hardware::wmi_variant::{bytes_to_variant, u32_to_variant, variant_to_bytes};
    use omen_rs::model::error::HardwareError;

    #[test]
    fn bytes_variant_round_trips_non_empty_and_large_payloads() {
        let sig = [0x53u8, 0x45, 0x43, 0x55];
        let var = bytes_to_variant(&sig).expect("pack signature bytes");
        let unpacked = variant_to_bytes(&var).expect("unpack signature bytes");
        assert_eq!(unpacked, sig);

        let fan_payload: Vec<u8> = (0u8..128).collect();
        let big_var = bytes_to_variant(&fan_payload).expect("pack 128-byte payload");
        let big_out = variant_to_bytes(&big_var).expect("unpack 128-byte payload");
        assert_eq!(big_out, fan_payload);
    }

    #[test]
    fn bytes_variant_round_trips_empty_slice_safely() {
        let var = bytes_to_variant(&[]).expect("pack empty slice");
        let unpacked = variant_to_bytes(&var).expect("unpack empty slice");
        assert!(unpacked.is_empty());
    }

    #[test]
    fn variant_to_bytes_rejects_non_byte_array_variant() {
        let int_var = u32_to_variant(42);
        let err = variant_to_bytes(&int_var).unwrap_err();
        assert!(matches!(err, HardwareError::InvalidPayload(_)));
    }
}
