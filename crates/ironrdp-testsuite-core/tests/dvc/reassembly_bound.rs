use ironrdp_core::encode_vec;
use ironrdp_displaycontrol::client::DisplayControlClient;
use ironrdp_dvc::pdu::{DataFirstPdu, DataPdu, DrdynvcDataPdu};
use ironrdp_dvc::{DrdynvcClient, DvcClientProcessor, DvcProcessor as _};
use ironrdp_egfx::client::{GraphicsPipelineClient, GraphicsPipelineHandler};
use ironrdp_pdu::PduResult;
use ironrdp_svc::{SvcMessage, SvcProcessor as _};
use rstest::rstest;

const CHANNEL_ID: u32 = 7;

struct Sink;

impl GraphicsPipelineHandler for Sink {}

fn graphics_pipeline() -> GraphicsPipelineClient {
    GraphicsPipelineClient::new(Box::new(Sink), None)
}

fn display_control() -> DisplayControlClient {
    DisplayControlClient::new(|_| Ok(Vec::new()))
}

fn send(client: &mut DrdynvcClient, pdu: DrdynvcDataPdu) -> PduResult<Vec<SvcMessage>> {
    client.process(&encode_vec(&pdu).expect("encode carrier"))
}

fn drdynvc_with(channel: impl DvcClientProcessor + 'static) -> DrdynvcClient {
    let mut client = DrdynvcClient::new();
    client
        .attach_established_dynamic_channel(CHANNEL_ID, channel)
        .expect("established channel");
    client
}

// oracle: mutant the processors dropping the configured reassembly bound
#[test]
fn the_reassembly_bound_is_unset_by_default() {
    assert_eq!(graphics_pipeline().max_message_size(), None);
    assert_eq!(display_control().max_message_size(), None);
}

// oracle: mutant the processors dropping the configured reassembly bound
#[test]
fn the_processors_report_the_configured_reassembly_bound() {
    assert_eq!(
        graphics_pipeline().with_max_message_size(1024).max_message_size(),
        Some(1024)
    );
    assert_eq!(display_control().with_max_message_size(64).max_message_size(), Some(64));
}

#[derive(Debug, Clone, Copy)]
enum Channel {
    GraphicsPipeline,
    DisplayControl,
}

fn bounded_channel(channel: Channel, max: usize) -> DrdynvcClient {
    match channel {
        Channel::GraphicsPipeline => drdynvc_with(graphics_pipeline().with_max_message_size(max)),
        Channel::DisplayControl => drdynvc_with(display_control().with_max_message_size(max)),
    }
}

// oracle: mutant the processors dropping the configured reassembly bound
#[rstest]
fn a_message_declared_past_the_bound_is_refused(
    #[values(Channel::GraphicsPipeline, Channel::DisplayControl)] channel: Channel,
) {
    let mut client = bounded_channel(channel, 8);
    send(
        &mut client,
        DrdynvcDataPdu::DataFirst(DataFirstPdu::new(CHANNEL_ID, 9, vec![0; 4])),
    )
    .expect_err("a total of 9 bytes exceeds a bound of 8");
}

// oracle: mutant the processors dropping the configured reassembly bound
#[rstest]
fn an_unfragmented_message_past_the_bound_is_refused(
    #[values(Channel::GraphicsPipeline, Channel::DisplayControl)] channel: Channel,
) {
    let mut client = bounded_channel(channel, 8);
    send(&mut client, DrdynvcDataPdu::Data(DataPdu::new(CHANNEL_ID, vec![0; 9])))
        .expect_err("9 bytes exceed a bound of 8");
}
