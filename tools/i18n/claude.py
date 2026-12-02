"""The Claude API for the translation tools (translate.py, tools/website/translate_site.py): one
request, its text and what it cost.

The key: ANTHROPIC_API_KEY, else %USERPROFILE%\\.mdm-dev\\anthropic.key (never in the repo).
Needs: pip install anthropic.

The rules a request carries (the system prompt: a language's rules, glossary and style guide) are
the same for every batch of that language: they are cached, so a language's later batches pay a
tenth for them. A request Claude declines on a policy ground is run again by the API on its
fallback model (`fallbacks: "default"`); one declined by every model is an error, as a failed
request is (the caller tries again or keeps the English).
"""

import os
import threading
from pathlib import Path

# Dollars per million tokens: input, output, cache write (5 minutes), cache read.
PRICES = {
    "claude-opus-5-5": (4.0, 20.0, 5.0, 0.20),
    "claude-sonnet-5-5": (2.0, 10.0, 2.5, 0.10),
    "claude-haiku-5-5": (0.10, 0.50, 0.125, 0.01),
}

_client = None
_lock = threading.Lock()


def is_claude(model):
    """A model this module answers for (Claude's own id, not an OpenRouter route)."""
    return bool(model) and model.startswith("claude-")


def key():
    found = os.environ.get("ANTHROPIC_API_KEY")
    if not found:
        path = Path.home() / ".mdm-dev" / "anthropic.key"
        if path.exists():
            found = path.read_text(encoding="utf-8").strip()
    return found or None


def client():
    global _client
    with _lock:
        if _client is None:
            import anthropic

            found = key()
            if not found:
                raise SystemExit("no Claude API key: set ANTHROPIC_API_KEY or write "
                                 "%USERPROFILE%\\.mdm-dev\\anthropic.key")
            # The SDK tries a 429, a 5xx or a dropped connection again by itself, backing off.
            _client = anthropic.Anthropic(api_key=found, max_retries=8, timeout=600.0)
        return _client


def ask(model, system, user, on_usage, max_tokens=32000, effort="medium"):
    """Claude's answer to `user` under `system`, its text. What the request cost goes to
    `on_usage` (as translate.Spend counts it: dollars, tokens in, tokens out), answered or not.
    Raises RuntimeError when it gives no answer."""
    import anthropic

    try:
        with client().beta.messages.stream(
            model=model,
            max_tokens=max_tokens,
            betas=["server-side-fallback-2026-07-01"],
            fallbacks="default",
            system=[{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}],
            output_config={"effort": effort},
            messages=[{"role": "user", "content": user}],
        ) as stream:
            message = stream.get_final_message()
    except anthropic.APIStatusError as e:
        raise RuntimeError(f"HTTP {e.status_code}: {e.message[:300]}") from e
    except anthropic.APIConnectionError as e:
        raise RuntimeError(f"connection: {e}") from e
    u = message.usage
    written = u.cache_creation_input_tokens or 0
    read = u.cache_read_input_tokens or 0
    p_in, p_out, p_write, p_read = PRICES.get(message.model, PRICES.get(model, PRICES["claude-opus-5-5"]))
    usage = {
        "cost": (u.input_tokens * p_in + u.output_tokens * p_out + written * p_write + read * p_read) / 1e6,
        "prompt_tokens": u.input_tokens + written + read,
        "completion_tokens": u.output_tokens,
    }
    on_usage(usage)
    if message.stop_reason == "refusal":
        raise RuntimeError("declined by every model")
    text = "".join(b.text for b in message.content if b.type == "text")
    if message.stop_reason == "max_tokens":
        raise RuntimeError(f"cut at {max_tokens} tokens")
    return text
