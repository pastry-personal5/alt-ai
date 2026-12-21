# P5-M1 — HEIF image input architecture

Status: Archived

Test native HEIF and HEIC delivery before changing the public request path. If a route qualifies, use the existing image bytes and connector framing. [Backend research](../research/jpeg-heif-heic-backend-input.md)

## Qualify the delivery path

The first test round covered the existing local Ollama profile. The second uses the same synthetic image variants on Codex App Server, Claude Code print mode, and Qwen Code ACP. Run a positive image recognition control for each route and distinguish CLI framing or preprocessing failures from inference endpoint rejections.

1. Use synthetic stills with different known colors, shapes, and counts, plus equivalent JPEG controls. Identify each source fixture’s declared MIME type, brands, and primary-image codec. Test `image/heif` and `image/heic` separately with conforming files. If a fixture conforms to both registrations, record the overlap and limit the coverage claim to the tested codec.
2. Probe raw bytes through Ollama’s native chat route on the cloud-disabled loopback profile, Ollama 0.40.3, and a qualified `qwen3.6:35b-a3b` digest. Record the exact server version and digest. Ollama’s chat image field carries bytes, so record the caller MIME label and the actual container and codec. Compare HTTP and terminal outcomes and check that model answers match the fixtures. A failing JPEG control leaves the experiment inconclusive.
3. Record the outcome for each source format and profile in the [findings](phases/phase-5/milestone-01-heif-image-input-findings.md). For unsupported formats, document the reason, evidence, and any caller-side workaround. Submit the findings to the owner and stop at the [review gate](milestone-01-heif-image-input-overview.md#owner-review-gate).

## Integrate a native path if qualified and approved

Extend only local Ollama admission. Match capability evidence to the complete request shape and allow PNG and WebP only on the installed model digest. Limit WebP admission to simple opaque VP8 and VP8L stills with valid RIFF framing. Preserve the exact wire bytes and the existing JPEG qualification on both digests.

1. Keep caller-owned bytes in [`Part::Image`](../../src/api/request.rs). Check MIME type, container, codec, profile, and request shape in [media validation](../../src/media.rs) and [request admission](../../src/runtime/request.rs). Preserve the encoded image bytes and enforce the input and full serialized request limits.
2. Align [capability inspection](../../src/runtime/inspect.rs) with request admission for the caller MIME type. Use the existing connector’s profile, version, model, and request-shape gates. Exercise inspection and execution on the same supported and excluded combinations.
3. Run offline admission and wire checks, then verify the route through the public API with the synthetic fixtures. Check live recognition, typed outcomes for rejected inputs, and JPEG and PNG regressions. Publish the qualified scope and link the limitations from the [support matrix](../phase-1/evidence/README.md).
