<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Kind;
use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;

final class KindTest extends TestCase
{
    #[Test]
    public function kinds_come_from_mime_types(): void
    {
        $this->assertSame(Kind::Image, Kind::ofMime('image/png'));
        $this->assertSame(Kind::Video, Kind::ofMime('video/mp4; codecs=avc1'));
        $this->assertSame(Kind::Pdf, Kind::ofMime('application/pdf'));
        $this->assertSame(Kind::Archive, Kind::ofMime('application/zip'));
        $this->assertSame(Kind::Spreadsheet, Kind::ofMime('application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'));
        $this->assertSame(Kind::Document, Kind::ofMime('application/vnd.openxmlformats-officedocument.wordprocessingml.document'));
        $this->assertSame(Kind::Presentation, Kind::ofMime('application/vnd.ms-powerpoint'));
        $this->assertSame(Kind::Spreadsheet, Kind::ofMime('text/csv'));
        $this->assertSame(Kind::Text, Kind::ofMime('text/plain'));
        $this->assertSame(Kind::Text, Kind::ofMime('application/json'));
        $this->assertSame(Kind::Other, Kind::ofMime('application/octet-stream'));
    }

    #[Test]
    public function the_extension_decides_when_the_mime_type_does_not(): void
    {
        $this->assertSame(Kind::Spreadsheet, Kind::ofExtension('XLSX'));
        $this->assertSame(Kind::Presentation, Kind::ofExtension('key'));
        $this->assertSame(Kind::Image, Kind::ofFile('application/octet-stream', 'photo.heic'));
        $this->assertSame(Kind::Pdf, Kind::ofFile('application/pdf', 'photo.heic'));
        $this->assertSame(Kind::Other, Kind::ofFile('application/octet-stream', 'README'));
    }

    #[Test]
    public function kinds_round_trip_as_text(): void
    {
        foreach (Kind::cases() as $kind) {
            $this->assertSame($kind, Kind::from($kind->value));
        }
        $this->assertCount(12, Kind::cases());
    }
}
