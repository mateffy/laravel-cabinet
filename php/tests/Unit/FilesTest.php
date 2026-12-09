<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Support\Files;
use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;

final class FilesTest extends TestCase
{
    #[Test]
    public function file_names_are_cleaned(): void
    {
        $this->assertSame('passwd', Files::cleanName('../../etc/passwd'));
        $this->assertSame('report.pdf', Files::cleanName('C:\\Users\\me\\report.pdf'));
        $this->assertSame('env', Files::cleanName('.env'));
        $this->assertSame('file', Files::cleanName("  \0 "));
        $this->assertSame(254, strlen(Files::cleanName(str_repeat('ä', 200))));
        $this->assertSame("a\u{2215}b", Files::titleName('a/b'));
    }

    #[Test]
    public function types_come_from_bytes_then_names(): void
    {
        $this->assertSame('image/png', Files::sniff("\x89PNG\r\n\x1a\n...."));
        $this->assertSame('image/webp', Files::sniff('RIFF....WEBPVP8 '));
        $this->assertSame('image/avif', Files::sniff("\0\0\0\x1cftypavif"));
        $this->assertSame('video/mp4', Files::sniff("\0\0\0\x1cftypisom"));
        $this->assertNull(Files::sniff('hello'));
        $this->assertSame('text/csv', Files::mimeOf('name,email', 'contacts.csv'));
        $this->assertSame('application/pdf', Files::mimeOf('%PDF-1.4', 'notes.txt'));
        $this->assertSame('application/vnd.openxmlformats-officedocument.wordprocessingml.document', Files::mimeOf("PK\x03\x04", 'offer.docx'));
        $this->assertSame('application/zip', Files::mimeOf("PK\x03\x04", 'bundle'));
        $this->assertSame('application/octet-stream', Files::mimeOf('???', 'blob'));
    }

    #[Test]
    public function stored_originals_keep_a_safe_extension(): void
    {
        $this->assertSame('pdf', Files::storedExtension('Offer.PDF', 'application/pdf'));
        $this->assertSame('jpg', Files::storedExtension('photo', 'image/jpeg'));
        $this->assertSame('txt', Files::storedExtension('notes.t x t', 'text/plain'));
        $this->assertSame('bin', Files::storedExtension('blob', 'application/octet-stream'));
        $this->assertSame('bin', Files::storedExtension('a.verylongextension', 'application/x-unknown'));
    }
}
