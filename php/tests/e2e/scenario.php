<?php

declare(strict_types=1);

/**
 * The end-to-end scenario: real HTTP over TCP against a `testbench serve` process (`run.sh`
 * starts it), a real SQLite database, and real local storage. Nothing here goes through the test
 * kernel: every step is a request with `curl`, and the bytes are compared on disk.
 *
 *     php php/tests/e2e/scenario.php http://127.0.0.1:PORT WORKDIR [REPORT]
 *
 * It prints one line for every check and exits non-zero when a check fails.
 */

$base = rtrim($argv[1] ?? '', '/');
$work = rtrim($argv[2] ?? '', '/');
$report = $argv[3] ?? null;

if ($base === '' || $work === '') {
    fwrite(STDERR, "usage: scenario.php http://127.0.0.1:PORT WORKDIR [REPORT]\n");
    exit(2);
}

$storage = $work.'/storage';
$photo = (string) file_get_contents(__DIR__.'/fixtures/photo.png');
$pdf = (string) file_get_contents(__DIR__.'/fixtures/offer.pdf');
$failed = 0;
$checks = 0;
$transcript = [];
$started = microtime(true);

/** One line per check: `ok` or `FAIL`, the check, and what it saw. */
function check(string $name, bool $passed, mixed $saw = null): void
{
    global $failed, $checks, $transcript;
    $checks++;
    if (! $passed) {
        $failed++;
    }
    $line = sprintf('%s %s%s', $passed ? 'ok  ' : 'FAIL', $name, $saw === null ? '' : ' — '.json_encode($saw, JSON_UNESCAPED_SLASHES));
    printf("   %s\n", $line);
    $transcript[] = $line;
}
function same(string $name, mixed $expected, mixed $actual): void
{
    check($name, $expected === $actual, ['expected' => $expected, 'actual' => $actual]);
}

function contains(string $name, string $needle, string $haystack): void
{
    check($name, str_contains($haystack, $needle), ['needle' => $needle, 'haystack' => substr($haystack, 0, 200)]);
}

function fail(string $message): never
{
    printf("\n!! %s\n", $message);
    exit(1);
}

/**
 * One HTTP request with curl, over TCP.
 *
 * @param  array{headers?: list<string>, body?: string, multipart?: array<string, mixed>}  $options
 * @return array{status: int, headers: array<string, string>, body: string}
 */
function request(string $method, string $url, array $options = []): array
{
    $headers = [];
    $curl = curl_init($url);
    curl_setopt_array($curl, [
        CURLOPT_CUSTOMREQUEST => $method,
        CURLOPT_RETURNTRANSFER => true,
        CURLOPT_HEADERFUNCTION => function ($curl, string $line) use (&$headers): int {
            if (str_contains($line, ':')) {
                [$name, $value] = explode(':', $line, 2);
                $headers[strtolower(trim($name))] = trim($value);
            }

            return strlen($line);
        },
        CURLOPT_TIMEOUT => 30,
    ]);
    if (isset($options['headers'])) {
        curl_setopt($curl, CURLOPT_HTTPHEADER, $options['headers']);
    }
    if (isset($options['body'])) {
        curl_setopt($curl, CURLOPT_POSTFIELDS, $options['body']);
    }
    if (isset($options['multipart'])) {
        curl_setopt($curl, CURLOPT_POSTFIELDS, $options['multipart']);
    }
    $body = curl_exec($curl);
    $error = curl_error($curl);
    $status = (int) curl_getinfo($curl, CURLINFO_RESPONSE_CODE);
    curl_close($curl);
    if ($body === false) {
        fail("{$method} {$url} failed: {$error}");
    }

    return ['status' => $status, 'headers' => $headers, 'body' => (string) $body];
}

/** The JSON body of a response, or a failure with the body in the message. */
function json(array $response, string $what): array
{
    $decoded = json_decode($response['body'], true);
    if (! is_array($decoded)) {
        fail("{$what} did not answer JSON (status {$response['status']}): ".substr($response['body'], 0, 300));
    }

    return $decoded;
}

/** A request with a JSON body. */
function jsonRequest(string $method, string $url, array $data): array
{
    return request($method, $url, [
        'headers' => ['Content-Type: application/json', 'Accept: application/json'],
        'body' => json_encode($data, JSON_UNESCAPED_SLASHES),
    ]);
}

/** A multipart upload over the wire, with the bytes of a real fixture. */
function upload(string $url, string $folder, string $name, string $bytes, string $mime): array
{
    return request('POST', $url, [
        'headers' => ['Accept: application/json'],
        'multipart' => [
            'folder' => $folder,
            'file' => new CURLStringFile($bytes, $name, $mime),
        ],
    ]);
}

function api(string $base, string $path): string
{
    return $base.$path;
}

/** The bytes on disk of an entry, by its path in `cabinet/`: `{id}/{name}`. */
function diskPath(string $storage, string $id, string $name): string
{
    return "{$storage}/cabinet/{$id}/{$name}";
}

/**
 * Whether the file is gone. `clearstatcache()` is not optional: the CLI process asked for the
 * same path moments ago, when the upload had just written it, and PHP may answer from the stat
 * cache even though the server has since removed the file.
 */
function gone(string $path): bool
{
    clearstatcache(true, $path);

    return ! is_file($path);
}

printf("cabinet end-to-end scenario\n");

$json = ['Accept: application/json'];

// 0. The fixture app answers, and it can make the contacts the folders hang from.

same('0 ping answers 200', 200, request('GET', api($base, '/_test/ping'))['status']);
$contact = '01jzcontact00000000000000aa';
$second = '01jzcontact00000000000000bb';
$third = '01jzcontact00000000000000cc';
same('0 the contact is made', 201, jsonRequest('POST', api($base, '/_test/contacts'), ['id' => $contact, 'name' => 'Acme Corp'])['status']);
jsonRequest('POST', api($base, '/_test/contacts'), ['id' => $second, 'name' => 'Globex']);
jsonRequest('POST', api($base, '/_test/contacts'), ['id' => $third, 'name' => 'Initech']);

$documents = "contacts/{$contact}/documents";
$images = "contacts/{$contact}/images";
$photos = "contacts/{$second}/images";

// 1. The listing of a fixed folder: the JSON shape the React components read.

$listing = request('GET', api($base, '/cabinet/folders?path='.rawurlencode($documents)), ['headers' => $json]);
same('1 listing answers 200', 200, $listing['status']);
$data = json($listing, 'folders');
same('1 folder path', $documents, $data['folder']['path'] ?? null);
same('1 folder kind', 'fixed', $data['folder']['kind'] ?? null);
same('1 folder label', 'Documents', $data['folder']['label'] ?? null);
same('1 folder is not editable', false, $data['folder']['editable'] ?? null);
same('1 breadcrumbs end at the folder', $documents, $data['breadcrumbs'][count($data['breadcrumbs']) - 1]['path'] ?? null);
same('1 the folder is empty', [], $data['entries'] ?? null);
same('1 rules: accepts', ['pdf', 'document', 'text'], $data['rules']['accepts'] ?? null);
same('1 rules: max bytes', 1048576, $data['rules']['max_bytes'] ?? null);
check('1 the built-in actions are there', in_array('download', array_column($data['actions'] ?? [], 'name'), true), array_column($data['actions'] ?? [], 'name'));

// 2. A user folder inside the fixed folder. It inherits the rules of the fixed folder.

$created = jsonRequest('POST', api($base, '/cabinet/folders'), ['parent' => $documents, 'name' => 'Offers']);
same('2 the folder is created', 201, $created['status']);
$offers = "{$documents}/Offers";
$folder = json($created, 'folder');
same('2 the folder path', $offers, $folder['path'] ?? null);
same('2 a user folder is editable', true, $folder['editable'] ?? null);
$data = json(request('GET', api($base, '/cabinet/folders?path='.rawurlencode($documents)), ['headers' => $json]), 'folders');
check('2 the new folder is in the listing', in_array($offers, array_column($data['folders'] ?? [], 'path'), true), array_column($data['folders'] ?? [], 'path'));
$data = json(request('GET', api($base, '/cabinet/folders?path='.rawurlencode($offers)), ['headers' => $json]), 'folders');
same('2 the user folder inherits the fixed rules', ['pdf', 'document', 'text'], $data['rules']['accepts'] ?? null);

// 3. A real PNG and a real PDF, as multipart uploads into the folders that take them.

$uploaded = upload(api($base, '/cabinet/entries'), $images, 'photo.png', $photo, 'image/png');
same('3 the PNG is uploaded', 201, $uploaded['status']);
$photoEntry = json($uploaded, 'entries')['entry'] ?? [];
$photoId = (string) ($photoEntry['id'] ?? '');
same('3 the PNG name', 'photo.png', $photoEntry['name'] ?? null);
same('3 the PNG kind', 'image', $photoEntry['kind'] ?? null);
same('3 the PNG mime', 'image/png', $photoEntry['mime'] ?? null);
same('3 the PNG size', strlen($photo), $photoEntry['size'] ?? null);
same('3 the PNG source is the disk', 'disk', $photoEntry['source'] ?? null);
same('3 the PNG folder', $images, $photoEntry['folder'] ?? null);
same('3 nothing was replaced', [], json($uploaded, 'entries')['replaced'] ?? null);

$uploaded = upload(api($base, '/cabinet/entries'), $offers, 'offer.pdf', $pdf, 'application/pdf');
same('3 the PDF is uploaded', 201, $uploaded['status']);
$pdfEntry = json($uploaded, 'entries')['entry'] ?? [];
$pdfId = (string) ($pdfEntry['id'] ?? '');
same('3 the PDF kind', 'pdf', $pdfEntry['kind'] ?? null);
same('3 the PDF mime', 'application/pdf', $pdfEntry['mime'] ?? null);
same('3 the PDF size', strlen($pdf), $pdfEntry['size'] ?? null);

// 4. The listing and the entry back: kind, mime, size, URLs.

$data = json(request('GET', api($base, '/cabinet/folders?path='.rawurlencode($images)), ['headers' => $json]), 'folders');
same('4 the images folder holds the PNG', ['photo.png'], array_column($data['entries'] ?? [], 'name'));
$photoEntry = $data['entries'][0] ?? [];
same('4 the PNG kind in the listing', 'image', $photoEntry['kind'] ?? null);
same('4 the PNG mime in the listing', 'image/png', $photoEntry['mime'] ?? null);
same('4 the PNG size in the listing', strlen($photo), $photoEntry['size'] ?? null);
same('4 the content URL', "/cabinet/entries/{$photoId}/content", $photoEntry['url'] ?? null);
same('4 the download URL', "/cabinet/entries/{$photoId}/download", $photoEntry['download_url'] ?? null);
same('4 the variants', ['card' => "/cabinet/entries/{$photoId}/variants/card", 'thumb' => "/cabinet/entries/{$photoId}/variants/thumb"], $photoEntry['variants'] ?? null);
same('4 the preview is an image', 'image', $photoEntry['preview']['type'] ?? null);

$entryResponse = request('GET', api($base, "/cabinet/entries/{$photoId}"), ['headers' => $json]);
same('4 the entry back answers 200', 200, $entryResponse['status']);
$entry = json($entryResponse, 'entry');
same('4 the entry id', $photoId, $entry['entry']['id'] ?? null);
same('4 no references yet', [], $entry['references'] ?? null);

// 5. `/content` and `/download` answer the same bytes; a range answers 206 with the slice.

$content = request('GET', api($base, "/cabinet/entries/{$photoId}/content"));
same('5 content answers 200', 200, $content['status']);
same('5 content type', 'image/png', $content['headers']['content-type'] ?? null);
check('5 content is the uploaded bytes', $content['body'] === $photo, hash('sha256', $content['body']));

$download = request('GET', api($base, "/cabinet/entries/{$photoId}/download"));
same('5 download answers 200', 200, $download['status']);
same('5 download is the uploaded bytes', $photo, $download['body']);
contains('5 download has the entry name', 'photo.png', $download['headers']['content-disposition'] ?? '');

$range = request('GET', api($base, "/cabinet/entries/{$photoId}/content"), ['headers' => ['Range: bytes=0-9']]);
same('5 range answers 206', 206, $range['status']);
same('5 range slice', substr($photo, 0, 10), $range['body']);
same('5 range content-range', 'bytes 0-9/'.strlen($photo), $range['headers']['content-range'] ?? null);

// 6. A variant is made on the first request and the bytes land in the storage directory.

$variant = request('GET', api($base, "/cabinet/entries/{$photoId}/variants/thumb"));
same('6 variant answers 200', 200, $variant['status']);
same('6 variant type', 'image/webp', $variant['headers']['content-type'] ?? null);
$thumbPath = diskPath($storage, $photoId, 'thumb.webp');
check('6 thumb.webp is on disk', is_file($thumbPath), $thumbPath);
same('6 the served bytes are the file on disk', (string) file_get_contents($thumbPath), $variant['body']);
$size = @getimagesize($thumbPath);
same('6 the thumb is 64 × 64 webp', [64, 64, 'image/webp'], [$size[0] ?? null, $size[1] ?? null, $size['mime'] ?? null]);

$card = request('GET', api($base, "/cabinet/entries/{$photoId}/variants/card"));
same('6 card answers 200', 200, $card['status']);
same('6 card type', 'image/jpeg', $card['headers']['content-type'] ?? null);
$cardPath = diskPath($storage, $photoId, 'card.jpg');
check('6 card.jpg is on disk', is_file($cardPath), $cardPath);
$size = @getimagesize($cardPath);
same('6 the card is a 64 × 48 jpeg (contain never upscales)', [64, 48, 'image/jpeg'], [$size[0] ?? null, $size[1] ?? null, $size['mime'] ?? null]);

// 7. Rename, move, reorder, duplicate; a delete takes the file off the disk.

$renamed = jsonRequest('PATCH', api($base, "/cabinet/entries/{$photoId}"), ['name' => 'renamed.png']);
same('7 rename answers 200', 200, $renamed['status']);
same('7 the new name', 'renamed.png', json($renamed, 'entry')['name'] ?? null);
check('7 the file on disk keeps its name: the original bytes stay `original.png`', is_file(diskPath($storage, $photoId, 'original.png')), diskPath($storage, $photoId, 'original.png'));
$content = request('GET', api($base, "/cabinet/entries/{$photoId}/content"));
contains('7 the content is served under the new name', 'inline; filename=renamed.png', $content['headers']['content-disposition'] ?? '');

$moved = jsonRequest('PATCH', api($base, "/cabinet/entries/{$pdfId}"), ['folder' => $images]);
same('7 a move that the target rules refuse answers 422', 422, $moved['status']);
contains('7 the refusal names what the folder takes', 'this folder accepts image, not pdf', $moved['body']);
same('7 the refused move left the entry where it was', $offers, json(request('GET', api($base, "/cabinet/entries/{$pdfId}"), ['headers' => $json]), 'entry')['entry']['folder'] ?? null);

$first = json(upload(api($base, '/cabinet/entries'), $photos, 'a.png', $photo, 'image/png'), 'entries')['entry'] ?? [];
$last = json(upload(api($base, '/cabinet/entries'), $photos, 'b.png', $photo, 'image/png'), 'entries')['entry'] ?? [];
same('7 reorder answers 200', 200, jsonRequest('PATCH', api($base, "/cabinet/entries/{$last['id']}"), ['position' => 0])['status']);
$data = json(request('GET', api($base, '/cabinet/folders?path='.rawurlencode($photos)), ['headers' => $json]), 'folders');
same('7 the listing is in the new order', ['b.png', 'a.png'], array_column($data['entries'] ?? [], 'name'));

$duplicated = jsonRequest('POST', api($base, "/cabinet/entries/{$pdfId}/duplicates"), ['folder' => $documents]);
same('7 duplicate answers 201', 201, $duplicated['status']);
$copy = json($duplicated, 'entry');
same('7 the copy is in the target folder', $documents, $copy['folder'] ?? null);
check('7 the copy has a new id', ($copy['id'] ?? '') !== $pdfId, $copy['id'] ?? null);
check('7 the copy has its own bytes on disk', is_file(diskPath($storage, (string) $copy['id'], 'original.pdf')), diskPath($storage, (string) $copy['id'], 'original.pdf'));
same('7 the copy is in the target folder', $documents, $copy['folder'] ?? null);

$deleted = request('DELETE', api($base, "/cabinet/entries/".(string) $copy['id']), ['headers' => $json]);
same('7 the copy is deleted', 204, $deleted['status']);
check('7 the deleted copy is gone from disk', gone(diskPath($storage, (string) $copy['id'], 'original.pdf')), diskPath($storage, (string) $copy['id'], 'original.pdf'));

// 8. A reference shows up in `EntryDetails.references`; a `restrict` role refuses the delete.

$attach = jsonRequest('POST', api($base, '/_test/references'), ['contact' => $third, 'role' => 'locked', 'entry' => $first['id']]);
same('8 the reference is stored', 204, $attach['status']);
$details = json(request('GET', api($base, "/cabinet/entries/{$first['id']}"), ['headers' => $json]), 'entry');
same('8 the reference is in the details', ['contact', $third, 'locked'], array_slice(array_values($details['references'][0] ?? []), 0, 3));
same('8 the reference has the contact title', 'Initech', $details['references'][0]['title'] ?? null);
same('8 the reference has the contact url', "/contacts/{$third}", $details['references'][0]['url'] ?? null);

$refused = request('DELETE', api($base, "/cabinet/entries/{$first['id']}"), ['headers' => $json]);
same('8 a restricted delete answers 409', 409, $refused['status']);
contains('8 the message names the contact', 'Initech', $refused['body']);
check('8 the restricted file is still on disk', is_file(diskPath($storage, $first['id'], 'original.png')), diskPath($storage, $first['id'], 'original.png'));

same('8 the reference is released', 204, jsonRequest('POST', api($base, '/_test/references'), ['contact' => $third, 'role' => 'locked', 'entry' => $first['id'], 'detach' => true])['status']);
same('8 the entry is deleted after the release', 204, request('DELETE', api($base, "/cabinet/entries/{$first['id']}"), ['headers' => $json])['status']);
check('8 the deleted file is gone from disk', gone(diskPath($storage, $first['id'], 'original.png')), diskPath($storage, $first['id'], 'original.png'));

// 9. The error paths: 404, 422, 403.

$missing = str_repeat('a', 26);
$notFound = request('GET', api($base, "/cabinet/entries/{$missing}"), ['headers' => $json]);
same('9 an unknown entry answers 404', 404, $notFound['status']);
same('9 the message names the id', "no entry `{$missing}`", json($notFound, 'entry')['message'] ?? null);

$badUpload = upload(api($base, '/cabinet/entries'), $images, 'offer.pdf', $pdf, 'application/pdf');
same('9 a PDF into the images folder answers 422', 422, $badUpload['status']);
contains('9 the message says what the folder takes', 'this folder accepts image, not pdf', $badUpload['body']);

$refusedUpload = upload(api($base, '/cabinet/entries'), $offers, 'photo.png', $photo, 'image/png');
same('9 an image into the documents folder answers 422', 422, $refusedUpload['status']);
contains('9 the user folder keeps the fixed rules', 'this folder accepts pdf, document, text, not image', $refusedUpload['body']);

$noFile = request('POST', api($base, '/cabinet/entries'), ['headers' => $json, 'multipart' => ['folder' => $offers]]);
same('9 an upload without a file answers 422', 422, $noFile['status']);
check('9 the errors name the file', isset(json($noFile, 'entries')['errors']['file']), json($noFile, 'entries')['errors'] ?? null);

same('9 the authorizer refuses the folder', 403, request('GET', api($base, '/cabinet/folders?path=forbidden'), ['headers' => $json])['status']);
same('9 the authorizer refuses the upload', 403, upload(api($base, '/cabinet/entries'), 'forbidden', 'photo.png', $photo, 'image/png')['status']);
check('9 nothing was written for the refused upload', ! is_dir("{$storage}/cabinet/forbidden"), "{$storage}/cabinet/forbidden");
// The end: the storage directory holds what the database says it should.

$names = array_column(json(request('GET', api($base, '/cabinet/folders?path='.rawurlencode($images)), ['headers' => $json]), 'folders')['entries'] ?? [], 'name');
same('end the images folder holds exactly the PNG', ['renamed.png'], $names);
check('end the PNG exists on disk as original.png', is_file(diskPath($storage, $photoId, 'original.png')), diskPath($storage, $photoId, 'original.png'));
check('end the PDF exists on disk', is_file(diskPath($storage, $pdfId, 'original.pdf')), diskPath($storage, $pdfId, 'original.pdf'));

$seconds = microtime(true) - $started;
$summary = sprintf('%d checks, %d failed, %.1f s', $checks, $failed, $seconds);

if ($report !== null) {
    file_put_contents($report, "# Cabinet PHP end-to-end run\n\n{$summary}\n\n```\n".implode("\n", $transcript)."\n```\n");
}

printf("\n%s\n", $failed === 0 ? "PASS — {$summary}" : "FAIL — {$summary}");

exit($failed === 0 ? 0 : 1);
