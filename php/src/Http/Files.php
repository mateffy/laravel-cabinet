<?php

namespace Cabinet\Http;

use Cabinet\Models\Entry;
use Illuminate\Filesystem\FilesystemAdapter;
use Symfony\Component\HttpFoundation\BinaryFileResponse;
use Symfony\Component\HttpFoundation\HeaderUtils;
use Symfony\Component\HttpFoundation\Response;

/** File responses: from the local path with byte ranges when the disk is local, else streamed. */
final class Files
{
    public static function inline(Entry $entry, string $path, string $name, string $mime): Response
    {
        return self::respond($entry, $path, $name, $mime, HeaderUtils::DISPOSITION_INLINE);
    }

    public static function download(Entry $entry, string $path, string $name): Response
    {
        return self::respond($entry, $path, $name, $entry->mime ?? 'application/octet-stream', HeaderUtils::DISPOSITION_ATTACHMENT);
    }

    /**
     * Types that a browser may show inline. Others, such as HTML and SVG, could run scripts on
     * the origin of the app, so they go as plain bytes.
     */
    public static function safeInlineType(string $mime): string
    {
        $base = strtolower(trim(explode(';', $mime, 2)[0]));
        $safe = (str_starts_with($base, 'image/') && $base !== 'image/svg+xml')
            || str_starts_with($base, 'video/')
            || str_starts_with($base, 'audio/')
            || in_array($base, ['application/pdf', 'text/plain', 'text/csv'], true);

        return $safe ? $base : 'application/octet-stream';
    }

    private static function respond(Entry $entry, string $path, string $name, string $mime, string $disposition): Response
    {
        $disk = $entry->filesystem();
        abort_unless($disk->exists($path), 404);
        $headers = [
            'Content-Type' => $mime,
            'X-Content-Type-Options' => 'nosniff',
        ];
        if ($disk instanceof FilesystemAdapter && self::isLocal($disk)) {
            $response = new BinaryFileResponse($disk->path($path), 200, $headers);
            $response->setContentDisposition($disposition, $name, self::fallbackName($name));

            return $response;
        }

        return $disk->response($path, $name, $headers, $disposition);
    }

    private static function isLocal(FilesystemAdapter $disk): bool
    {
        return $disk->getAdapter() instanceof \League\Flysystem\Local\LocalFilesystemAdapter;
    }

    private static function fallbackName(string $name): string
    {
        $ascii = preg_replace('/[^\x20-\x7e]|[%\/\\\\"]/', '_', $name) ?? 'file';

        return $ascii === '' ? 'file' : $ascii;
    }
}
