use omnipotent_format::{
    DocumentId,
    bundle::{Bundle, DIMENSIONS, Directory, Header, SUBVECTORS, inverse_norm, quantize},
    package::PassageRef,
};
use zerocopy::{IntoBytes, little_endian::U32};

#[test]
fn packed_arrays_borrow_unaligned_bytes_and_pq_only_selects_candidates() {
    let mut q = [0i8; DIMENSIONS];
    q[0] = 127;
    let mut negative = q;
    negative[0] = -127;
    let h = Header::new(2, 0, "test", 6, 6);
    let mut bytes = vec![0xff];
    bytes.extend(h.as_bytes());
    bytes.extend([0, 2, 2].map(U32::new).as_bytes());
    bytes.extend([inverse_norm(&q); 2].map(U32::new).as_bytes());
    bytes.resize(1 + h.directory_len(), 0);
    bytes.extend([q, negative].as_bytes());
    let book = bytes.len();
    bytes.resize(book + 65536, 0);
    bytes[book] = 127;
    bytes.extend([[0u8; SUBVECTORS], [1u8; SUBVECTORS]].as_bytes());
    let vector_start = bytes.len();
    bytes.extend([negative, q].as_bytes());
    bytes.extend([inverse_norm(&q); 2].map(U32::new).as_bytes());
    let p = PassageRef::new(DocumentId(0), None, 0, 1).unwrap();
    bytes.extend([p; 2].as_bytes());
    bytes.extend(U32::new(0).as_bytes());
    let d = Directory::parse(&bytes[1..]).unwrap();
    assert_eq!(d.vectors_offset(), (vector_start - 1) as u64);
    assert_eq!(d.vectors_offset() % 16, 0);
    let bundle = Bundle::parse(&bytes[1..]).unwrap();
    assert_eq!(
        bundle.vectors().as_bytes().as_ptr(),
        bytes[vector_start..].as_ptr()
    );
    assert_eq!(bundle.search(&q, 1, 1, 1).unwrap()[0].row, 0);
    assert_eq!(bundle.search(&q, 1, 2, 1).unwrap()[0].row, 1);
    assert!(bundle.search(&[0; 256], 1, 2, 1).is_err());
    assert!(bundle.article(DocumentId(0)).is_err());
    for len in [
        0,
        31,
        32,
        h.directory_len() - 1,
        vector_start,
        bytes.len() - 2,
    ] {
        assert!(Bundle::parse(&bytes[1..1 + len]).is_err());
    }
    bytes[1 + 28] = 255;
    assert!(Bundle::parse(&bytes[1..]).is_err());
    bytes[1 + 28] = 6;
    bytes[8] = 1;
    assert!(Bundle::parse(&bytes[1..]).is_err());
}

#[test]
fn quantization_is_symmetric_and_rejects_invalid_input() {
    let mut x = [0.; 256];
    assert!(quantize(&x).is_err());
    x[..4].copy_from_slice(&[-0.25, 0.25, 0.125, -0.125]);
    assert_eq!(&quantize(&x).unwrap()[..4], &[-127, 127, 64, -64]);
    x[42] = f32::NAN;
    assert!(quantize(&x).is_err());
}
