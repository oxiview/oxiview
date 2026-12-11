use super::*;

// A 1×1 opaque red RGB PNG.
const RED_PIXEL_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\
    \0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0\x90wS\xde\
    \0\0\0\x0cIDAT\x78\x9c\x63\xf8\xcf\xc0\0\0\x03\x01\x01\0\xc9\xfe\x92\xef\
    \0\0\0\0IEND\xaeB\x60\x82";

#[test]
fn rich_clipboard_uses_one_item_and_interoperates_with_plain_text() {
    let board = NSPasteboard::pasteboardWithUniqueName();
    let contents = ClipboardContents {
        text: Some("数学 😀".into()),
        png: Some(b"\x89PNG\r\n\x1a\n".to_vec()),
    };
    let request = RequestId(1);
    assert_eq!(
        rich_clipboard_on(&board, &DesktopCommand::WriteClipboard(contents.clone())),
        Ok(DesktopResponse::Applied)
    );
    let items = board.pasteboardItems().expect("clipboard items");
    assert_eq!(items.len(), 1);
    assert_eq!(
        rich_clipboard_on(&board, &DesktopCommand::ReadClipboard),
        Ok(DesktopResponse::Clipboard(contents.clone()))
    );
    assert_eq!(
        clipboard_on(&board, &ClipboardRequest::Read { id: request }),
        Ok(ClipboardResponse::Read(contents.text))
    );
    assert_eq!(
        clipboard_on(
            &board,
            &ClipboardRequest::Write {
                id: request,
                text: "replacement".into(),
            },
        ),
        Ok(ClipboardResponse::Written)
    );
    assert_eq!(
        rich_clipboard_on(&board, &DesktopCommand::ReadClipboard),
        Ok(DesktopResponse::Clipboard(ClipboardContents {
            text: Some("replacement".into()),
            png: None,
        }))
    );
    assert_eq!(
        rich_clipboard_on(
            &board,
            &DesktopCommand::WriteClipboard(ClipboardContents::default()),
        ),
        Ok(DesktopResponse::Applied)
    );
    assert_eq!(
        rich_clipboard_on(&board, &DesktopCommand::ReadClipboard),
        Ok(DesktopResponse::Clipboard(ClipboardContents::default()))
    );
}

#[test]
fn clipboard_converts_tiff_only_images_to_png() {
    let board = NSPasteboard::pasteboardWithUniqueName();
    let fixture = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(RED_PIXEL_PNG))
        .expect("PNG fixture decodes");
    let tiff = fixture.TIFFRepresentation().expect("TIFF fixture encodes");
    let item = NSPasteboardItem::new();
    // SAFETY: This is AppKit's static NSString for the public.tiff pasteboard type.
    let tiff_type = unsafe { NSPasteboardTypeTIFF };
    assert!(item.setData_forType(&tiff, tiff_type));
    board.clearContents();
    assert!(board.writeObjects(&NSArray::from_slice(&[ProtocolObject::from_ref(&*item)])));

    let png = read_png(&board)
        .expect("TIFF conversion succeeds")
        .expect("PNG data is present");
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let decoded = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(&png))
        .expect("converted PNG decodes");
    assert_eq!((decoded.pixelsWide(), decoded.pixelsHigh()), (1, 1));
    assert_eq!(
        decoded.colorAtX_y(0, 0).expect("converted pixel"),
        fixture.colorAtX_y(0, 0).expect("fixture pixel")
    );
}

#[test]
fn clipboard_reports_invalid_tiff_and_prefers_explicit_png() {
    let board = NSPasteboard::pasteboardWithUniqueName();
    // SAFETY: These are AppKit's static NSString constants for TIFF and PNG.
    let (tiff_type, png_type) = unsafe { (NSPasteboardTypeTIFF, NSPasteboardTypePNG) };
    let invalid = NSData::with_bytes(b"invalid image data");
    let item = NSPasteboardItem::new();
    assert!(item.setData_forType(&invalid, tiff_type));
    board.clearContents();
    assert!(board.writeObjects(&NSArray::from_slice(&[ProtocolObject::from_ref(&*item)])));
    assert_eq!(
        rich_clipboard_on(&board, &DesktopCommand::ReadClipboard),
        Err(DesktopError::Failed(
            "Could not decode TIFF from the clipboard".into()
        ))
    );

    let item = NSPasteboardItem::new();
    assert!(item.setData_forType(&invalid, tiff_type));
    assert!(item.setData_forType(&NSData::with_bytes(RED_PIXEL_PNG), png_type));
    board.clearContents();
    assert!(board.writeObjects(&NSArray::from_slice(&[ProtocolObject::from_ref(&*item)])));
    assert_eq!(read_png(&board), Ok(Some(RED_PIXEL_PNG.to_vec())));
}

#[test]
fn file_url_conversion_preserves_unicode_and_literal_percent_characters() {
    let path = "/notes/数学 😀 %2F.md";
    let file = NSURL::fileURLWithPath(&NSString::from_str(path));
    assert_eq!(file_path(&file), Some(PathBuf::from(path)));
    let remote = NSURL::URLWithString(&NSString::from_str("https://example.org/notes.md"))
        .expect("well-formed HTTP URL");
    assert_eq!(file_path(&remote), None);
}

#[test]
fn plain_text_clipboard_requests_round_trip_on_private_pasteboard() {
    let board = NSPasteboard::pasteboardWithUniqueName();
    let write_id = RequestId(u64::MAX);
    let read_id = RequestId(u64::MAX - 1);
    let sample = "Copy & paste\n中文 👩‍💻";
    assert_eq!(
        clipboard_on(
            &board,
            &ClipboardRequest::Write {
                id: write_id,
                text: sample.into(),
            },
        ),
        Ok(ClipboardResponse::Written)
    );
    assert_eq!(
        clipboard_on(&board, &ClipboardRequest::Read { id: read_id }),
        Ok(ClipboardResponse::Read(Some(sample.into())))
    );
}
