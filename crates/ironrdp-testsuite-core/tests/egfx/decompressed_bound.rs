use ironrdp_dvc::DvcProcessor as _;
use ironrdp_egfx::client::{GraphicsPipelineClient, GraphicsPipelineHandler};
use ironrdp_graphics::zgfx::{Compressor, Decompressor, ZgfxError, wrap_uncompressed};

const MIB: usize = 1024 * 1024;

struct Sink;

impl GraphicsPipelineHandler for Sink {}

/// A single compressed segment expanding to `len` bytes of `0xAB`.
fn compressed_single(len: usize) -> Vec<u8> {
    let compressed = Compressor::new().compress(&vec![0xAB; len]).expect("compress");
    let mut message = vec![0xE0, 0x24]; // SINGLE, RDP8 compressed
    message.extend_from_slice(&compressed);
    message
}

/// A multipart message of `count` compressed segments, each expanding to `len` bytes of `0xAB`.
fn compressed_multipart(count: u16, len: usize) -> Vec<u8> {
    let compressed = Compressor::new().compress(&vec![0xAB; len]).expect("compress");
    let total = u32::try_from(len * usize::from(count)).expect("total fits u32");
    let mut message = vec![0xE1]; // MULTIPART
    message.extend_from_slice(&count.to_le_bytes());
    message.extend_from_slice(&total.to_le_bytes());
    for _ in 0..count {
        let size = u32::try_from(compressed.len() + 1).expect("segment size fits u32");
        message.extend_from_slice(&size.to_le_bytes());
        message.push(0x24); // RDP8 compressed
        message.extend_from_slice(&compressed);
    }
    message
}

/// A multipart message: an uncompressed segment of `first` bytes, then `count` compressed segments each expanding to
/// `len` bytes.
fn uncompressed_then_compressed_multipart(first: usize, count: u16, len: usize) -> Vec<u8> {
    let compressed = Compressor::new().compress(&vec![0xAB; len]).expect("compress");
    let total = u32::try_from(first + len * usize::from(count)).expect("total fits u32");
    let mut message = vec![0xE1]; // MULTIPART
    message.extend_from_slice(&(count + 1).to_le_bytes());
    message.extend_from_slice(&total.to_le_bytes());
    let size = u32::try_from(first + 1).expect("segment size fits u32");
    message.extend_from_slice(&size.to_le_bytes());
    message.push(0x04); // RDP8, uncompressed
    message.extend(core::iter::repeat_n(0xCD, first));
    for _ in 0..count {
        let size = u32::try_from(compressed.len() + 1).expect("segment size fits u32");
        message.extend_from_slice(&size.to_le_bytes());
        message.push(0x24); // RDP8 compressed
        message.extend_from_slice(&compressed);
    }
    message
}

/// Whether `error`'s source chain holds a ZGFX error matching `refusal`.
fn caused_by_zgfx(error: &(dyn core::error::Error + 'static), refusal: impl Fn(&ZgfxError) -> bool) -> bool {
    let mut source = Some(error);
    while let Some(error) = source {
        if error.downcast_ref::<ZgfxError>().is_some_and(&refusal) {
            return true;
        }
        source = error.source();
    }
    false
}

// oracle: mutant the decompressor ignoring the configured segment bound
#[test]
fn a_segment_up_to_the_configured_segment_bound_decompresses() {
    let mut decompressor = Decompressor::new().with_max_segment_bytes(MIB);
    let mut output = Vec::new();
    decompressor
        .decompress(&compressed_single(MIB), &mut output)
        .expect("a segment at the bound");
    assert_eq!(output.len(), MIB);
}

// oracle: mutant the decompressor ignoring the configured segment bound
#[test]
fn a_segment_past_the_configured_segment_bound_is_refused() {
    let mut decompressor = Decompressor::new().with_max_segment_bytes(MIB);
    let mut output = Vec::new();
    let error = decompressor
        .decompress(&compressed_single(MIB + 1), &mut output)
        .expect_err("one byte past the bound");
    assert!(
        matches!(error, ZgfxError::SegmentDecompressedSizeExceedsLimit { limit, .. } if limit == MIB),
        "got {error:?}"
    );
    assert!(output.len() <= MIB);
}

// oracle: mutant the decompressor ignoring the configured message bound
#[test]
fn a_multipart_message_up_to_the_configured_message_bound_decompresses() {
    let mut decompressor = Decompressor::new().with_max_message_bytes(2 * MIB);
    let mut output = Vec::new();
    decompressor
        .decompress(&compressed_multipart(4, MIB / 2), &mut output)
        .expect("a message at the bound");
    assert_eq!(output.len(), 2 * MIB);
}

// oracle: mutant the decompressor checking the message bound only after a segment
#[test]
fn a_multipart_message_past_the_configured_message_bound_is_refused_within_it() {
    let mut decompressor = Decompressor::new().with_max_message_bytes(2 * MIB);
    let mut output = Vec::new();
    let error = decompressor
        .decompress(&compressed_multipart(3, MIB), &mut output)
        .expect_err("3 MiB past a 2 MiB bound");
    assert!(
        matches!(error, ZgfxError::MultipartTotalExceedsBudget { budget, .. } if budget == 2 * MIB),
        "got {error:?}"
    );
    assert!(output.len() <= 2 * MIB, "output {} past the bound", output.len());
}

// oracle: mutant the decompressor applying the message bound to multipart messages only
#[test]
fn a_single_segment_past_the_configured_message_bound_is_refused() {
    let mut decompressor = Decompressor::new().with_max_message_bytes(MIB);
    let mut output = Vec::new();
    decompressor
        .decompress(&compressed_single(MIB + 1), &mut output)
        .expect_err("one byte past the bound");
    assert!(output.len() <= MIB);
}

// oracle: mutant the decompressor bounding compressed segments only
#[test]
fn uncompressed_segments_past_the_configured_message_bound_are_refused() {
    let mut decompressor = Decompressor::new().with_max_message_bytes(MIB);
    let mut output = Vec::new();
    decompressor
        .decompress(&wrap_uncompressed(&vec![0xAB; MIB + 1]), &mut output)
        .expect_err("one byte past the bound");
    assert!(output.len() <= MIB);
}

// oracle: mutant the decompressor growing the output by amortized doubling past the message bound
#[test]
fn the_output_capacity_stays_within_the_configured_message_bound() {
    const BOUND: usize = 4 * MIB;
    // The odd-sized first segment sets the capacity; doubling from it reaches 4,000,004 and next 8,000,008, past the
    // bound, while the message's 4,150,001 bytes stay within it.
    let message = uncompressed_then_compressed_multipart(1_000_001, 7, 450_000);
    let mut decompressor = Decompressor::new().with_max_message_bytes(BOUND);
    let mut output = Vec::new();
    decompressor
        .decompress(&message, &mut output)
        .expect("a message within the bound");
    assert_eq!(output.len(), 4_150_001);
    assert!(
        output.capacity() <= BOUND,
        "capacity {} past the bound",
        output.capacity()
    );
}

// oracle: mutant the client ignoring the configured bounds
#[test]
fn the_graphics_pipeline_client_applies_the_configured_bounds() {
    let mut client = GraphicsPipelineClient::new(Box::new(Sink), None).with_max_decompressed_message_bytes(MIB);
    let Err(error) = client.process(0, &compressed_multipart(2, MIB)) else {
        panic!("a 2 MiB message past a 1 MiB message bound");
    };
    assert!(
        caused_by_zgfx(
            &error,
            |e| matches!(e, ZgfxError::MultipartTotalExceedsBudget { budget, .. } if *budget == MIB)
        ),
        "got {error:?}"
    );

    let mut client = GraphicsPipelineClient::new(Box::new(Sink), None).with_max_decompressed_segment_bytes(MIB);
    let Err(error) = client.process(0, &compressed_single(MIB + 1)) else {
        panic!("a segment past a 1 MiB segment bound");
    };
    assert!(
        caused_by_zgfx(
            &error,
            |e| matches!(e, ZgfxError::SegmentDecompressedSizeExceedsLimit { limit, .. } if *limit == MIB)
        ),
        "got {error:?}"
    );

    // Control: under the default bounds the same message passes the decompressor and fails only to decode as PDUs.
    let mut client = GraphicsPipelineClient::new(Box::new(Sink), None);
    let Err(error) = client.process(0, &compressed_multipart(2, MIB)) else {
        panic!("0xAB bytes are no GFX PDU");
    };
    assert!(!caused_by_zgfx(&error, |_| true), "got {error:?}");
}
