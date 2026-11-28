use ironrdp_core::{decode, encode_vec};
use ironrdp_pdu::rdp::server_error_info::{ErrorInfo, ProtocolIndependentCode, ServerSetErrorInfoPdu};

// oracle: spec MS-RDPBCGR §2.2.5.1.1, errorInfo is a 32-bit little-endian code; ERRINFO_LOGOFF_BY_USER is 0x0000000C
#[test]
fn a_known_code_decodes_to_its_variant() {
    let pdu = decode::<ServerSetErrorInfoPdu>(&[0x0c, 0x00, 0x00, 0x00]).expect("decode");
    assert_eq!(
        pdu,
        ServerSetErrorInfoPdu(ErrorInfo::ProtocolIndependentCode(
            ProtocolIndependentCode::LogoffByUser
        ))
    );
    assert_eq!(pdu.0.code(), 0x0000_000C);
}

// oracle: spec MS-RDPBCGR §2.2.5.1.1, the code list defines no 0x00000008, and a server may send codes added after it
#[test]
fn an_unknown_code_is_kept_as_its_raw_value() {
    let bytes = [0x08, 0x00, 0x00, 0x00];
    let pdu = decode::<ServerSetErrorInfoPdu>(&bytes).expect("an unknown code still decodes");
    assert_eq!(pdu, ServerSetErrorInfoPdu(ErrorInfo::Unknown(0x0000_0008)));
    assert_eq!(pdu.0.code(), 0x0000_0008);
    assert_eq!(encode_vec(&pdu).expect("encode"), bytes);
}

// oracle: spec MS-RDPBCGR §2.2.5.1.1, the field is a 32-bit code
#[test]
fn an_unknown_code_has_a_description_naming_it() {
    assert!(ErrorInfo::Unknown(0xdead_beef).description().contains("0xdeadbeef"));
}
