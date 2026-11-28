use ironrdp_connector::{ClientConnector, ClientConnectorState, Credentials, Sequence as _};
use ironrdp_core::{WriteBuf, decode};
use ironrdp_pdu::mcs::SendDataRequest;
use ironrdp_pdu::nego::SecurityProtocol;
use ironrdp_pdu::rdp::ClientInfoPdu;
use ironrdp_pdu::x224::X224;

fn connector(enable_credssp: bool) -> ClientConnector {
    let mut config = super::test_config();
    config.enable_credssp = enable_credssp;
    config.credentials = Credentials::UsernamePassword {
        username: "alice".to_owned(),
        password: "secret".to_owned(),
    };
    ClientConnector::new(config, "127.0.0.1:3389".parse().unwrap())
}

/// The connector past CredSSP, as a driver leaves it once NLA succeeded.
fn connector_after_credssp() -> ClientConnector {
    let mut connector = connector(true);
    connector.state = ClientConnectorState::Credssp {
        selected_protocol: SecurityProtocol::HYBRID_EX,
    };
    connector.mark_credssp_as_done();
    connector
}

fn client_info_credentials(mut connector: ClientConnector) -> ironrdp_pdu::rdp::client_info::Credentials {
    connector.state = ClientConnectorState::SecureSettingsExchange {
        io_channel_id: 1003,
        user_channel_id: 1002,
    };
    let mut output = WriteBuf::new();
    connector.step_no_input(&mut output).expect("Client Info PDU");
    let data = decode::<X224<SendDataRequest<'_>>>(output.filled()).unwrap().0;
    decode::<ClientInfoPdu>(data.user_data.as_ref())
        .unwrap()
        .client_info
        .credentials
}

// oracle: mutant keeping the password in the connector's configuration once CredSSP no longer needs it
#[test]
fn the_password_is_cleared_once_credssp_is_done() {
    let connector = connector_after_credssp();
    for credentials in [&connector.config.credentials, &connector.config.clone().credentials] {
        assert!(
            matches!(
                credentials,
                Credentials::UsernamePassword { username, password } if username == "alice" && password.is_empty()
            ),
            "the configuration still holds a password"
        );
    }
}

// oracle: spec MS-RDPBCGR §5.4.5.2, with CredSSP the server takes the user's credentials from the TSCredentials structure
#[test]
fn the_client_info_pdu_after_credssp_carries_the_username_and_no_password() {
    let credentials = client_info_credentials(connector_after_credssp());
    assert_eq!(credentials.username, "alice");
    assert_eq!(credentials.password, "");
}

// oracle: spec MS-RDPBCGR §2.2.1.11.1.1, without CredSSP the Client Info PDU carries the password for the logon
#[test]
fn the_client_info_pdu_without_credssp_still_carries_the_password() {
    let credentials = client_info_credentials(connector(false));
    assert_eq!(credentials.username, "alice");
    assert_eq!(credentials.password, "secret");
}
