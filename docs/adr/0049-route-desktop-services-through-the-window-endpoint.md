---
status: accepted
---

# Route desktop service requests and completions through their window endpoint

A window can close while a file picker is open or a drag is in progress. Several windows can use the same application-assigned request ID. AppKit also has one menu bar per application and one general pasteboard for the desktop. These different lifetimes need an explicit rule for delivering input and replies. [Platform services](0002-own-platform-backends.md) · [Threading](0003-window-threading-model.md)

For the M9 window-scoped services, the capability interface is the existing `WindowEndpoint` trait. The application reads a capability snapshot, queues an owned desktop command at the end of its turn and receives events through that endpoint. The adapter takes the requesting window's identity from the endpoint. The pair of window identity and request ID identifies a completion. A sheet returns selected paths, cancellation or failure. A drag that successfully starts returns a start acknowledgement and a later end event to the source. The destination receives its own drop event. Window destruction retires the pending native work. [Desktop messages](../../crates/oxiview-platform/src/desktop.rs)

The key window supplies the current menu items. AppKit binds an activation to the window and the installed menu that produced it. A different window may reuse its item IDs. The general pasteboard belongs to the desktop, while a read or write completion belongs to the requesting window. The headless adapter shares clipboard state across windows of one run and lets the driver deliver selection and drop events to a particular endpoint. [AppKit menus](../../crates/oxiview-platform-macos/src/macos/menu.rs) · [Headless services](../../crates/oxiview-platform-headless/src/desktop.rs)

Blocking service calls would stall every sibling on a shared window thread. Unscoped global callbacks would require applications to reconstruct window ownership and order late completions themselves. The asynchronous endpoint requires applications to track their outstanding requests, and lets both adapters deliver them in the same event loop as input and close. M6's editor session, plain-text clipboard and single-file panel messages keep their existing contracts.
