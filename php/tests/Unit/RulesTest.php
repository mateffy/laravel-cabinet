<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Kind;
use Cabinet\Rules;
use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;

final class RulesTest extends TestCase
{
    #[Test]
    public function rules_check_kind_then_source_then_size(): void
    {
        $rules = new Rules(accepts: [Kind::Image, Kind::Video], sources: ['disk', 'youtube'], maxBytes: 1024 * 1024);
        $this->assertNull($rules->refusal(Kind::Image, 'disk', 10));
        $this->assertSame('this folder accepts image, video, not pdf', $rules->refusal(Kind::Pdf, 'vimeo', 10 * 1024 * 1024));
        $this->assertSame('this folder accepts entries from disk, youtube, not from vimeo', $rules->refusal(Kind::Video, 'vimeo', null));
        $this->assertSame('this folder accepts files of up to 1.0 MB, and this file has 2.0 MB', $rules->refusal(Kind::Image, 'disk', 2 * 1024 * 1024));
        $this->assertNull((new Rules)->refusal(Kind::Other, 'anything', PHP_INT_MAX >> 4));
    }

    #[Test]
    public function megabytes_round_half_up(): void
    {
        $this->assertSame('0.0', Rules::megabytes(0));
        $this->assertSame('0.3', Rules::megabytes(262_144));
        $this->assertSame('5.0', Rules::megabytes(5 * 1024 * 1024));
        $this->assertSame('1.5', Rules::megabytes(1_572_864));
        $this->assertSame('0.1', Rules::megabytes(52_429));
    }

    #[Test]
    public function narrowing_never_widens(): void
    {
        $fixed = Rules::make(accepts: [Kind::Image, Kind::Video], maxMegabytes: 10, variants: ['thumb']);
        $inner = Rules::make(accepts: [Kind::Video, Kind::Pdf], maxMegabytes: 20, single: true, variants: ['card']);
        $narrowed = $fixed->narrow($inner);
        $this->assertSame([Kind::Video], $narrowed->accepts);
        $this->assertSame(10 * 1024 * 1024, $narrowed->maxBytes);
        $this->assertTrue($narrowed->single);
        $this->assertSame(['thumb'], $narrowed->variants);
        $this->assertEquals($fixed, $fixed->narrow(new Rules));
        $this->assertSame([Kind::Image, Kind::Video], $fixed->narrow(Rules::make(accepts: [Kind::Pdf]))->accepts);
    }

    #[Test]
    public function rules_have_the_json_of_the_specification(): void
    {
        $this->assertSame(
            ['accepts' => ['image'], 'sources' => [], 'max_bytes' => null, 'single' => false, 'variants' => ['thumb']],
            Rules::make(accepts: [Kind::Image], variants: ['thumb'])->toArray(),
        );
        $this->assertEquals(Rules::make(accepts: [Kind::Pdf], maxMegabytes: 2), Rules::fromArray(['accepts' => ['pdf'], 'max_bytes' => 2097152]));
    }
}
