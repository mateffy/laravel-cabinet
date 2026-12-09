<?php

/**
 * Writes the bytes of the end-to-end fixtures: a 64 × 48 PNG that is one blue `#123488` square
 * with a 4 × 4 yellow `#ffd700` block in the top-left corner, and a one-page PDF.
 *
 * Run it when the bytes of `photo.png` or `offer.pdf` must change:
 *
 *     php php/tests/e2e/fixtures/make.php
 *
 * It needs the `zlib` extension only; the bytes do not depend on GD or ImageMagick.
 */
$draw = static function (): string {
    $rows = '';
    for ($y = 0; $y < 48; $y++) {
        $row = "\x00"; // The PNG filter byte of the row: none.
        for ($x = 0; $x < 64; $x++) {
            $row .= $x < 4 && $y < 4 ? "\xff\xd7\x00" : "\x12\x34\x88";
        }
        $rows .= $row;
    }

    return $rows;
};

$chunk = static fn (string $type, string $data): string => pack('N', strlen($data)).$type.$data.pack('N', crc32($type.$data));

$png = "\x89PNG\r\n\x1a\n"
    .$chunk('IHDR', pack('NNCCCCC', 64, 48, 8, 2, 0, 0, 0))
    .$chunk('IDAT', gzcompress($draw(), 9))
    .$chunk('IEND', '');

$pdf = "%PDF-1.4\n"
    ."1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n"
    ."2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n"
    ."3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 216 144] /Contents 4 0 R >>\nendobj\n"
    ."4 0 obj\n<< /Length 44 >>\nstream\n0 0 0 rg\n0 0 216 144 re f\nBT /F1 24 Tf 24 72 Td (Cabinet) Tj ET\nendstream\nendobj\n"
    ."xref\n0 5\n0000000000 65535 f \ntrailer\n<< /Root 1 0 R /Size 5 >>\nstartxref\n0\n%%EOF\n";

file_put_contents(__DIR__.'/photo.png', $png);
file_put_contents(__DIR__.'/offer.pdf', $pdf);

printf("photo.png: %d bytes, sha256 %s\n", strlen($png), hash('sha256', $png));
printf("offer.pdf: %d bytes, sha256 %s\n", strlen($pdf), hash('sha256', $pdf));
