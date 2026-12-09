<?php

namespace Cabinet\Connectors;

use Cabinet\Exceptions\Misconfigured;
use Cabinet\Support\Json;

/**
 * The credentials of a connection, encrypted with AES-256-GCM. As specification section 9.8:
 * `cabinet1:{base64(nonce[12] || ciphertext || tag[16])}`. The key is HKDF-SHA256 over the app key
 * with the salt `cabinet` and the info `connections`. Both packages use the same `APP_KEY`.
 */
final class Credentials
{
    public const PREFIX = 'cabinet1:';

    private const NONCE_BYTES = 12;

    private const TAG_BYTES = 16;

    /** @param  array<string, mixed>  $credentials */
    public static function encrypt(array $credentials, ?string $nonce = null): string
    {
        $nonce ??= random_bytes(self::NONCE_BYTES);
        if (strlen($nonce) !== self::NONCE_BYTES) {
            throw new Misconfigured(['the nonce of the credentials must be 12 bytes']);
        }
        $tag = '';
        $ciphertext = openssl_encrypt(
            Json::encode($credentials),
            'aes-256-gcm',
            self::key(),
            OPENSSL_RAW_DATA,
            $nonce,
            $tag,
            '',
            self::TAG_BYTES,
        );
        if ($ciphertext === false) {
            // A PHP-level failure of a valid AES-256-GCM call with a 12-byte nonce; no test can make it fail.
            throw new Misconfigured(['cabinet could not encrypt the credentials of a connection']);
        }

        return self::PREFIX.base64_encode($nonce.$ciphertext.$tag);
    }

    /** @return array<string, mixed> */
    public static function decrypt(string $stored): array
    {
        if (! str_starts_with($stored, self::PREFIX)) {
            throw new Misconfigured(['the credentials of a connection do not start with `cabinet1:`']);
        }
        $raw = base64_decode(substr($stored, strlen(self::PREFIX)), true);
        if ($raw === false || strlen($raw) < self::NONCE_BYTES + self::TAG_BYTES) {
            throw new Misconfigured(['the credentials of a connection are not valid base64']);
        }
        $nonce = substr($raw, 0, self::NONCE_BYTES);
        $tag = substr($raw, -self::TAG_BYTES);
        $ciphertext = substr($raw, self::NONCE_BYTES, -self::TAG_BYTES);
        $plaintext = openssl_decrypt($ciphertext, 'aes-256-gcm', self::key(), OPENSSL_RAW_DATA, $nonce, $tag);
        if ($plaintext === false) {
            throw new Misconfigured(['cabinet could not decrypt the credentials of a connection; is APP_KEY the same?']);
        }
        $decoded = json_decode($plaintext, true);
        if (! is_array($decoded)) {
            throw new Misconfigured(['the credentials of a connection are not a JSON object']);
        }

        return $decoded;
    }

    /** The 32-byte key, from `APP_KEY`. */
    public static function key(): string
    {
        $appKey = config('app.key');
        $appKey = is_string($appKey) ? $appKey : '';
        if (str_starts_with($appKey, 'base64:')) {
            $appKey = base64_decode(substr($appKey, 7), true) ?: '';
        }
        if ($appKey === '') {
            throw new Misconfigured(['APP_KEY is not set, and cabinet needs it to encrypt the credentials of a connection']);
        }

        return hash_hkdf('sha256', $appKey, 32, 'connections', 'cabinet');
    }
}
