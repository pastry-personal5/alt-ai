# P5-M14 oMLX thinking architecture

Status: Archived

Set the thinking flag when building the oMLX Chat Completions body. The public `OmlxOptions` type retains its existing shape.

Send false for default requests, unset oMLX options, and explicit false. Send true for `OmlxOptions::enable_thinking = Some(true)`. Exercise all four inputs through the public client in the loopback fixture and the reference Qwen4 live test.
