# Recorded answers

Real answers of real servers, for `../recorded.rs`. They come from the tests of
[Rig](https://github.com/0xPlaygrounds/rig), commit `9c6b251045f559baf4b3adb1381129180ce9110b`, folder
`crates/rig-cassette/fixtures/cassettes`. Rig's licence is in `LICENSE`. The bodies are unchanged: do not
edit them, also not the empty lines at the end, which belong to the last event.

| File | Recording, and number of the answer in it |
| --- | --- |
| `claude-call.sse` | `anthropic/models/sonnet_5_5/session.yaml`, 2 |
| `claude-two-calls.sse` | `anthropic/corpus_memory/serial_two_tools.yaml`, 0 |
| `openai-words-and-call.sse` | `openai/stateless_replay_matrix/commentary_before_a_tool_call_replays_with_its_phase.yaml`, 0 |
| `openai-cut.sse` | `openai/streaming_grammar/incomplete_max_output_tokens.yaml`, 0 |
| `openai-end-without-output.sse` | `chatgpt/streaming_tools/tool_call_completed_response_without_output.yaml`, 0 |
| `ollama-call.json` | `ollama/tools/optional_argument.yaml`, 0 |
| `ollama-words.sse` | `ollama/agentic/streaming_structured_output_with_tools.yaml`, 1 |
| `llamacpp-call.sse` | `llamacpp/streaming_tools/raw_followup_uses_tool_result_without_new_tool_calls.yaml`, 0 |
| `openrouter-call.sse` | `openrouter/agent_tool_sessions/sequential_complex_tool_calls_streaming.yaml`, 0 |
| `deepseek-call.sse` | `deepseek/streaming_tools/raw_stream_emits_required_zero_arg_tool_call.yaml`, 0 |
| `groq-thought-and-call.sse` | `groq/history_survival_matrix/streaming.yaml`, 3 |
| `venice-two-calls.sse` | `venice/corpus_matrix/memory_serial_two_tools.yaml`, 0 |

Gemini is missing: Rig talks to it in Google's own format, and SalmOS in the chat format of OpenAI.
