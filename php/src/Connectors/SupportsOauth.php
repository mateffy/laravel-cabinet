<?php

namespace Cabinet\Connectors;

/** A connector that connects an account through OAuth. Name the `oauth` capability too. */
interface SupportsOauth
{
    /** Where the browser goes to ask the user for permission. `$state` comes back with the code. */
    public function authorizeUrl(string $state, string $redirectUri): string;

    /**
     * Turns the code of the callback into credentials to store.
     *
     * @return array<string, mixed>
     */
    public function exchange(string $code, string $redirectUri): array;

    /**
     * Refreshes an expired token. The new credentials are stored. `null` keeps the old ones.
     *
     * @param  array<string, mixed>  $credentials
     * @return array<string, mixed>|null
     */
    public function refresh(array $credentials): ?array;

    /**
     * Whether the access token of these credentials is expired.
     *
     * @param  array<string, mixed>  $credentials
     */
    public function expired(array $credentials): bool;
}
