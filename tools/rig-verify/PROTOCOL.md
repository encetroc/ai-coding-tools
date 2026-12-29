# rig-verify semantic protocol 1

## Why a small socket

[AT-SPI actions](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Action.html) and [component geometry](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Component.html) are useful sources of actions and extents. [AccessKit](https://accesskit.dev/) exposes accessibility semantics for custom-rendered UI. Reuse an existing accessibility tree, names, roles and action handlers where available. Keep platform accessibility available in ordinary use. A private display alone cannot guarantee an app exports an accessible tree or that a user's session bus refers to this run. Version 1 uses explicit application opt-in for stable IDs, custom capabilities and test isolation. No global bus discovery, framework adapter, application library or remote service is required.

## Transport

Only enable the verification listener when DEV_CHECK_SOCKET and DEV_CHECK_TOKEN are both set by rig-verify start. The launched executable itself binds the Unix stream socket in the supplied private directory, umask 077. Keep it open until exit. Launch the actual process directly or via exec. The supervisor checks Linux peer UID and PID before disclosing its random 128-bit token. The app must authenticate every request, keep credentials out of errors and omit sensitive values. Never expose a TCP port, arbitrary property evaluation, shell or code dispatch.

Exchange one LF-terminated UTF-8 JSON object each way per connection, maximum 65536 bytes including LF. Reject malformed, oversized or incomplete frames. The client closes and reconnects for the next request. Socket I/O timeout is two seconds per blocking operation. Startup waits for a successful hello, normally up to ten seconds. An unsupported version, wrong request sequence or disconnect fails the operation. Do not retry mutations automatically. A new explicit action may reconnect. The app should publish the socket only when ready to handle requests and route UI operations through the UI thread.

```json
{"version":1,"seq":1,"token":"EXAMPLE","op":"hello","id":"","value":null}
{"version":1,"seq":1,"result":{"version":1,"capabilities":["inspect","get","invoke","set","text","select","seek"],"renderer":{"name":"VulkanRenderer","api":"vulkan","class":"hardware","toolkit":"GTK4/Wayland"}}}
{"version":1,"seq":2,"token":"EXAMPLE","op":"get","id":"counter.increment","value":null}
{"version":1,"seq":2,"result":{"id":"counter.increment","parent":"counter","role":"button","name":"Increment","visible":true,"enabled":true,"focused":false,"selected":false,"window":4194358,"bounds":[187,193,246,31],"actions":["click","invoke"],"revision":0}}
{"version":1,"seq":3,"token":"EXAMPLE","op":"seek","id":"counter.timeline","value":80}
{"version":1,"seq":3,"result":{"id":"counter.timeline","value":80}}
{"version":1,"seq":4,"error":"unsupported action"}
```

The client assigns increasing integer seq values. Echo version and seq with exactly one result or error string. Declare only supported operations. Report actual renderer and hardware, software or unknown class when known. A rejected request must have no side effects.

## Semantics

* inspect returns a compact flat array, optionally restricted to the subtree rooted at id. Empty id selects the whole tree. get returns one node. IDs are stable application concepts independent of locale, order and layout. parent references another ID or null. Use accessible role and name, boolean visible, enabled, focused, selected, a typed JSON value when appropriate, optional inclusive range [min,max] and supported actions. Mark sensitive nodes with sensitive true and omit value. Never put secrets into names or captions.
* Unknown IDs return an object with the requested id and state absent. A retired instance can return state stale. Hidden and disabled objects retain their IDs and expose false visible or enabled. The client rejects these targets for mutation. The app should recheck state at dispatch.
* invoke calls an advertised handler. set replaces a typed value, text enters a string and select changes selection. seek is an example custom capability accepting an integer from 0 to 100. Validate types and ranges. Return updated state. Verify effects separately with expect or wait. Both use get and compare typed values with equals or boolean fields and state by name.
* On nested Wayland (`nested-niri`), `click` is a node action implemented entirely on the client through the private `zwlr_virtual_pointer_v1` protocol over the nested compositor socket (never global host devices). Never send a `click` RPC. Return window-local logical bounds `[left,top,width,height]` (or physical bounds with `"coordinate_space":"physical"` and `"scale"`), `"window"` (stable `app_id`, title, or compositor window ID), `"occluded"` (true when covered by an intra-window overlay), and a monotonic `revision` incremented only when this control successfully activates. The client fetches fresh geometry and niri `FocusedWindow`/`Windows`/`Outputs` state, verifies focus, occlusion, and bounds, injects private pointer motion and button press/release, and waits for revision advancement.
* [rig-bridge](../rig-bridge/) provides a reusable Rust implementation (`core` + feature-gated `desktop` adapter for `egui`) used by [fixtures/egui-demo](fixtures/egui-demo/), and [examples/counter.rs](examples/counter.rs) is a standalone headless single-node peer. None are required by rig-verify.
