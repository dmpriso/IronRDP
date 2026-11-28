use ironrdp_connector::{ClientConnector, Sequence as _};
use ironrdp_core::WriteBuf;

fn nla_connector() -> ClientConnector {
    let mut config = super::test_config();
    config.enable_tls = false;
    config.enable_credssp = true;
    ClientConnector::new(config, "127.0.0.1:3389".parse().unwrap())
}

fn connection_request(mut connector: ClientConnector) -> Vec<u8> {
    let mut output = WriteBuf::new();
    connector.step_no_input(&mut output).expect("connection request");
    output.filled().to_vec()
}

// oracle: spec MS-RDPBCGR §2.2.1.1, a Client X.224 Connection Request PDU without the optional routingToken and cookie fields
const REQUEST_WITHOUT_REQUEST_DATA: [u8; 19] = [
    0x03, 0x00, 0x00, 0x13, // TPKT header: version 3, length 19
    0x0e, // X.224 length indicator
    0xe0, // X.224 CR TPDU code
    0x00, 0x00, // DST-REF
    0x00, 0x00, // SRC-REF
    0x00, // class option
    0x01, // RDP_NEG_REQ type
    0x00, // flags
    0x08, 0x00, // length
    0x0a, 0x00, 0x00, 0x00, // requestedProtocols: PROTOCOL_HYBRID | PROTOCOL_HYBRID_EX
];

#[test]
fn without_request_data_sends_no_cookie() {
    let request = connection_request(nla_connector().without_request_data());
    assert_eq!(request, REQUEST_WITHOUT_REQUEST_DATA);
}

#[test]
fn without_request_data_sends_no_routing_token() {
    let connector = nla_connector()
        .with_load_balance_info("tsv://MS Terminal Services Plugin.1.Sessions".to_owned())
        .without_request_data();
    assert_eq!(connection_request(connector), REQUEST_WITHOUT_REQUEST_DATA);
}

#[test]
fn without_request_data_overrides_configured_request_data() {
    let mut connector = nla_connector().without_request_data();
    connector.config.request_data = Some(ironrdp_pdu::nego::NegoRequestData::cookie("alice".to_owned()));
    assert_eq!(connection_request(connector), REQUEST_WITHOUT_REQUEST_DATA);
}

// oracle: spec MS-RDPBCGR §2.2.1.1, the cookie field is "Cookie: mstshash=IDENTIFIER" terminated by CR LF
#[test]
fn the_default_request_carries_the_username_cookie() {
    let request = connection_request(nla_connector());
    let cookie = b"Cookie: mstshash=test\r\n";
    assert!(request.windows(cookie.len()).any(|window| window == cookie));
}
