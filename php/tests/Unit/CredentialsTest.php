<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Connectors\Credentials;
use Cabinet\Exceptions\Misconfigured;
use Cabinet\Tests\TestCase;
use PHPUnit\Framework\Attributes\Test;

final class CredentialsTest extends TestCase
{
    private const KEY = 'base64:'.'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=';

    #[Test]
    public function it_writes_the_format_of_section_9_8(): void
    {
        config(['app.key' => self::KEY]);
        $nonce = str_repeat("\x01", 12);
        $stored = Credentials::encrypt(['access_token' => 'abc', 'expires_at' => 123], $nonce);

        $this->assertStringStartsWith('cabinet1:', $stored);
        $raw = base64_decode(substr($stored, strlen('cabinet1:')), true);
        $this->assertIsString($raw);
        $this->assertSame($nonce, substr($raw, 0, 12));
        $this->assertGreaterThanOrEqual(12 + 16, strlen($raw));
        $this->assertSame(['access_token' => 'abc', 'expires_at' => 123], Credentials::decrypt($stored));
    }

    #[Test]
    public function the_key_is_hkdf_sha256_with_the_salt_cabinet_and_the_info_connections(): void
    {
        config(['app.key' => self::KEY]);
        $appKey = base64_decode(substr(self::KEY, 7), true);

        $this->assertSame(hash_hkdf('sha256', $appKey, 32, 'connections', 'cabinet'), Credentials::key());
    }

    #[Test]
    public function a_broken_stored_text_is_a_misconfigured_error(): void
    {
        config(['app.key' => self::KEY]);
        foreach (['cabinet1:', 'cabinet1:!!!', 'nonsense', 'cabinet1:'.base64_encode('short')] as $stored) {
            $this->assertThrows(fn () => Credentials::decrypt($stored), Misconfigured::class);
        }
        $other = Credentials::encrypt(['a' => 1]);
        config(['app.key' => 'base64:'.base64_encode(str_repeat('x', 32))]);
        $this->assertThrows(fn () => Credentials::decrypt($other), Misconfigured::class);
    }

    #[Test]
    public function it_reads_the_conformance_file_of_the_rust_crate(): void
    {
        $path = dirname(__DIR__, 3).'/spec/conformance/credentials.json';
        if (! is_file($path)) {
            $this->markTestSkipped('spec/conformance/credentials.json is not written yet');
        }
        $data = json_decode((string) file_get_contents($path), true);
        $this->assertIsArray($data, 'the conformance file is JSON');
        $key = $data['app_key'] ?? $data['key'] ?? null;
        $stored = $data['stored'] ?? null;
        $plaintext = $data['plaintext'] ?? $data['record'] ?? null;
        $this->assertIsString($key, 'the conformance file has the app key');
        $this->assertIsString($stored, 'the conformance file has the stored text');
        $this->assertIsArray($plaintext, 'the conformance file has the plaintext record');
        config(['app.key' => $key]);
        $this->assertSame($plaintext, Credentials::decrypt($stored));
    }
}
