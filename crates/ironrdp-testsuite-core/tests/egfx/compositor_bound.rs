use ironrdp_core::encode_vec;
use ironrdp_dvc::DvcProcessor as _;
use ironrdp_egfx::client::{GraphicsPipelineClient, GraphicsPipelineHandler};
use ironrdp_egfx::pdu::{
    CapabilitiesConfirmPdu, CapabilitiesV8Flags, CapabilitySet, CreateSurfacePdu, DeleteSurfacePdu, GfxPdu,
    PixelFormat, ResetGraphicsPdu,
};
use ironrdp_graphics::zgfx::wrap_uncompressed;
use ironrdp_pdu::PduResult;

const MIB: usize = 1024 * 1024;

struct Sink;

impl GraphicsPipelineHandler for Sink {}

fn send(client: &mut GraphicsPipelineClient, pdu: GfxPdu) -> PduResult<()> {
    client
        .process(0, &wrap_uncompressed(&encode_vec(&pdu).expect("encode PDU")))
        .map(|_| ())
}

fn active_client(client: GraphicsPipelineClient) -> GraphicsPipelineClient {
    let mut client = client;
    let confirm = CapabilitiesConfirmPdu::from_typed(&CapabilitySet::V8 {
        flags: CapabilitiesV8Flags::empty(),
    });
    send(&mut client, GfxPdu::CapabilitiesConfirm(confirm)).expect("confirm");
    client
}

fn create_surface(surface_id: u16, width: u16, height: u16) -> GfxPdu {
    GfxPdu::CreateSurface(CreateSurfacePdu {
        surface_id,
        width,
        height,
        pixel_format: PixelFormat::XRgb,
    })
}

/// One MiB of XRGB pixels: 512 * 512 * 4 bytes.
fn one_mib_surface(surface_id: u16) -> GfxPdu {
    create_surface(surface_id, 512, 512)
}

// oracle: mutant the compositor ignoring the configured bound
#[test]
fn surfaces_up_to_the_configured_bound_are_created() {
    let mut client =
        active_client(GraphicsPipelineClient::new(Box::new(Sink), None).with_max_compositor_bytes(2 * MIB));
    send(&mut client, one_mib_surface(1)).expect("first surface within the bound");
    send(&mut client, one_mib_surface(2)).expect("second surface reaches the bound exactly");
}

// oracle: mutant the compositor ignoring the configured bound
#[test]
fn a_surface_past_the_configured_bound_is_refused_with_an_error() {
    let mut client =
        active_client(GraphicsPipelineClient::new(Box::new(Sink), None).with_max_compositor_bytes(2 * MIB));
    send(&mut client, one_mib_surface(1)).expect("first surface");
    send(&mut client, one_mib_surface(2)).expect("second surface");
    send(&mut client, create_surface(3, 1, 1)).expect_err("one pixel past the bound");
}

// oracle: mutant the compositor ignoring the configured bound
#[test]
fn a_deleted_surface_returns_its_bytes_to_the_bound() {
    let mut client = active_client(GraphicsPipelineClient::new(Box::new(Sink), None).with_max_compositor_bytes(MIB));
    send(&mut client, one_mib_surface(1)).expect("surface at the bound");
    send(&mut client, GfxPdu::DeleteSurface(DeleteSurfacePdu { surface_id: 1 })).expect("delete");
    send(&mut client, one_mib_surface(2)).expect("the freed bytes are available again");
}

// oracle: mutant the compositor ignoring the configured bound
#[test]
fn the_configured_bound_survives_a_graphics_reset() {
    let mut client = active_client(GraphicsPipelineClient::new(Box::new(Sink), None).with_max_compositor_bytes(MIB));
    send(&mut client, one_mib_surface(1)).expect("surface at the bound");
    send(
        &mut client,
        GfxPdu::ResetGraphics(ResetGraphicsPdu {
            width: 512,
            height: 512,
            monitors: Vec::new(),
        }),
    )
    .expect("reset within the bound");
    send(&mut client, one_mib_surface(1)).expect("surface at the bound after the reset");
    send(&mut client, create_surface(2, 1, 1)).expect_err("the reset kept the configured bound");
}

// oracle: mutant the compositor ignoring the configured bound
#[test]
fn a_graphics_reset_past_the_configured_bound_is_refused() {
    let mut client = active_client(GraphicsPipelineClient::new(Box::new(Sink), None).with_max_compositor_bytes(MIB));
    send(
        &mut client,
        GfxPdu::ResetGraphics(ResetGraphicsPdu {
            width: 1024,
            height: 512,
            monitors: Vec::new(),
        }),
    )
    .expect_err("an output of 2 MiB exceeds a 1 MiB bound");
}

// oracle: mutant the compositor ignoring the configured bound
#[test]
fn the_default_bound_is_256_mib() {
    let mut client = active_client(GraphicsPipelineClient::new(Box::new(Sink), None));
    // Four 4096 x 4096 surfaces are 64 MiB each.
    for surface_id in 1..=4 {
        send(&mut client, create_surface(surface_id, 4096, 4096)).expect("within 256 MiB");
    }
    send(&mut client, create_surface(5, 1, 1)).expect_err("one pixel past 256 MiB");
}
