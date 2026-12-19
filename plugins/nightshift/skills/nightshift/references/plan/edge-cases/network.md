# Network — an item that calls an external service or transfers data over a network

## When it applies

The item sends requests to a remote service, receives a streamed response, or depends on DNS, TLS or a proxy to reach another system.

## Cases

- **Request accepted, response lost** — the remote side may have completed a write before the connection drops; a retry must not repeat the side effect.
- **Rate-limited or temporarily unavailable** — a service returns 429 or 503 with retry guidance; the client must respect it without retrying forever.
- **Interrupted response** — the connection closes before the response body is complete, leaving data that must not be treated as a successful result.
- **Endpoint identity fails** — DNS points somewhere unexpected or TLS validation fails; the client must not silently weaken verification to get through.

## Example lines

- WHEN a write is accepted but its response is lost THEN a retry reuses an idempotency key or checks the operation status before sending it again
- WHEN a 429 response includes Retry-After THEN the next attempt waits at least that long and still respects the item's deadline
- WHEN a connection closes before the response body is complete THEN the partial body is not stored or reported as success
- WHEN certificate validation fails THEN the item stops and reports the host and validation error without disabling verification
