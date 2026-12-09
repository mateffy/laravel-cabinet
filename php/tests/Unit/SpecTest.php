<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Attributes\Variant;
use Cabinet\Fit;
use Cabinet\Format;
use Cabinet\Spec;
use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;

final class SpecTest extends TestCase
{
    #[Test]
    public function sizes_for_each_fit(): void
    {
        $this->assertSame([[200, 100], [200, 100]], Spec::width(200)->targetSize(1000, 500));
        $this->assertSame([[200, 100], [200, 100]], Spec::height(100)->targetSize(1000, 500));
        $this->assertSame([[300, 150], [300, 150]], Spec::contain(300, 300)->targetSize(1000, 500));
        $this->assertSame([[600, 300], [300, 300]], Spec::cover(300, 300)->targetSize(1000, 500));
        $this->assertSame([[300, 300], [300, 300]], Spec::fill(300, 300)->targetSize(1000, 500));
        $this->assertSame([[1000, 500], [1000, 500]], Spec::original()->targetSize(1000, 500));
        $this->assertSame([[100, 50], [100, 50]], Spec::contain(300, 300)->targetSize(100, 50));
        $this->assertSame([[100, 50], [100, 50]], Spec::width(300)->targetSize(100, 50));
        $this->assertSame([[67, 100], [67, 100]], Spec::height(100)->targetSize(201, 300));
        $this->assertSame([[640, 640], [640, 640]], Spec::fill(640, 640)->targetSize(10, 10));
    }

    #[Test]
    public function the_attribute_gives_the_spec(): void
    {
        $this->assertEquals(Spec::cover(320, 320)->withFormat(Format::Webp), (new Variant(cover: [320, 320], format: Format::Webp))->spec());
        $this->assertEquals(new Spec(1920, null, Fit::Contain, null, 80), (new Variant(width: 1920, quality: 80))->spec());
        $this->assertEquals(Spec::original(), (new Variant)->spec());
        $this->assertSame(Format::Png, Spec::original()->outputFormat(null));
        $this->assertSame(Format::Jpeg, Spec::original()->outputFormat(Format::Jpeg));
    }
}
