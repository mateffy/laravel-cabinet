<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Tests\ConformanceCase;
use Illuminate\Http\UploadedFile;
use Illuminate\Testing\TestResponse;
use PHPUnit\Framework\Attributes\Test;

/**
 * The HTTP API fixtures of `spec/conformance/api/*.json`, run against the package's own kernel.
 *
 * One test per fixture file, each on the fixture app of {@see ConformanceCase}. The fixtures are
 * shared with the Rust runner (`rust/tests/api_conformance.rs`); where one fails, the difference
 * is a bug in one of the two packages.
 */
final class ApiConformanceTest extends ConformanceCase
{
    #[Test]
    public function folders(): void
    {
        $this->runFixture('folders.json');
    }

    #[Test]
    public function entries(): void
    {
        $this->runFixture('entries.json');
    }

    #[Test]
    public function references(): void
    {
        $this->runFixture('references.json');
    }

    #[Test]
    public function listing(): void
    {
        $this->runFixture('listing.json');
    }

    #[Test]
    public function actions(): void
    {
        $this->runFixture('actions.json');
    }

    #[Test]
    public function connections(): void
    {
        $this->runFixture('connections.json');
    }

    #[Test]
    public function remote(): void
    {
        $this->runFixture('remote.json');
    }

    #[Test]
    public function oauth(): void
    {
        $this->runFixture('oauth.json');
    }

    #[Test]
    public function access(): void
    {
        $this->runFixture('access.json');
    }

    private function runFixture(string $file): void
    {
        $path = __DIR__."/../../../spec/conformance/api/{$file}";
        $this->assertFileExists($path);
        $fixture = json_decode((string) file_get_contents($path), false, 512, JSON_THROW_ON_ERROR);
        $captured = [];
        foreach ($fixture->steps as $index => $step) {
            $number = $index + 1;
            if ($this->skipped($step, 'php')) {
                continue;
            }
            $request = $this->substitute($step->request, $captured);
            $response = $this->send($request);
            $this->assertSame(
                $step->status,
                $response->getStatusCode(),
                "{$file} step {$number}: {$request->method} {$request->path} answered {$response->getStatusCode()}, not {$step->status}: {$response->getContent()}",
            );
            // The captures are read first, so a step may use its own ID in its body.
            if (isset($step->capture)) {
                $body = json_decode($response->getContent(), false);
                foreach (get_object_vars($step->capture) as $name => $at) {
                    $captured[$name] = $this->atPath($body, $at, $file, $number);
                }
            }
            if (isset($step->json)) {
                $expected = $this->substitute($step->json, $captured);
                $actual = json_decode($response->getContent(), false);
                $subsequences = array_map('strval', (array) ($step->subsequence ?? []));
                $differences = [];
                $this->compare($expected, $actual, '$', $subsequences, $differences);
                $this->assertSame([], $differences, "{$file} step {$number}: the body differs:\n  ".implode("\n  ", $differences)."\nexpected: ".json_encode($expected)."\nactual:   ".$response->getContent());
            }
            if (isset($step->body)) {
                $expected = $this->substitute($step->body, $captured);
                $actual = $response->getContent();
                if ($actual === false) {
                    $actual = (string) $response->streamedContent();
                }
                $this->assertSame($expected, $actual, "{$file} step {$number}: the body differs");
            }
        }
    }

    private function skipped(object $step, string $side): bool
    {
        return isset($step->skip) && in_array($side, (array) $step->skip, true);
    }

    /** Sends the request of a step. */
    private function send(object $request): TestResponse
    {
        $method = strtoupper((string) $request->method);
        $uri = (string) $request->path;
        if (isset($request->query)) {
            $uri .= '?'.http_build_query((array) $request->query, '', '&', PHP_QUERY_RFC3986);
        }
        $server = ['HTTP_ACCEPT' => 'application/json'];
        foreach ((array) ($request->headers ?? []) as $name => $value) {
            $server['HTTP_'.strtoupper(str_replace('-', '_', (string) $name))] = (string) $value;
        }
        if (isset($request->multipart)) {
            $files = [];
            foreach ($this->files($request->multipart) as [$field, $file]) {
                $content = hex2bin((string) $file->content_hex);
                $this->assertNotFalse($content, "the fixture file `{$file->name}` is not hex");
                $files[$field] = UploadedFile::fake()->createWithContent((string) $file->name, $content);
            }

            return $this->call($method, $uri, (array) ($request->multipart->fields ?? []), [], $files, $server);
        }
        $content = isset($request->body) ? json_encode($request->body, JSON_THROW_ON_ERROR) : null;
        if ($content !== null) {
            $server['CONTENT_TYPE'] = 'application/json';
        }

        return $this->call($method, $uri, [], [], [], $server, $content);
    }

    /** @return list<array{0: string, 1: object}> */
    private function files(object $multipart): array
    {
        if (! isset($multipart->file)) {
            return [];
        }
        $given = is_array($multipart->file) ? $multipart->file : [$multipart->file];

        return array_map(fn (object $file) => [(string) ($file->field ?? 'file'), $file], $given);
    }

    /** Replaces `{{name}}` in every string with the captured value. */
    private function substitute(mixed $value, array $captured): mixed
    {
        if (is_string($value)) {
            if (preg_match('/^\{\{([^{}]+)\}\}$/', $value, $match) === 1) {
                $this->assertArrayHasKey($match[1], $captured, "`{{{$match[1]}}}` was not captured");

                return $captured[$match[1]];
            }
            foreach ($captured as $name => $replacement) {
                $value = str_replace('{{'.$name.'}}', is_string($replacement) ? $replacement : json_encode($replacement), $value);
            }

            return $value;
        }
        if (is_array($value)) {
            return array_map(fn (mixed $item) => $this->substitute($item, $captured), $value);
        }
        if (is_object($value)) {
            foreach (get_object_vars($value) as $name => $item) {
                $value->$name = $this->substitute($item, $captured);
            }

            return $value;
        }

        return $value;
    }

    /** The value at a dot path in a JSON body, such as `entries.0.id`. */
    private function atPath(mixed $value, string $at, string $file, int $number): mixed
    {
        foreach (explode('.', $at) as $segment) {
            if (is_object($value) && property_exists($value, $segment)) {
                $value = $value->$segment;
                continue;
            }
            if (is_array($value) && array_key_exists($segment, $value)) {
                $value = $value[$segment];
                continue;
            }
            $this->fail("{$file} step {$number}: `{$at}` is not in the body");
        }

        return $value;
    }

    /** Compares the expected body with the answer, after the normalization of the patterns. */
    private function compare(mixed $expected, mixed $actual, string $at, array $subsequences, array &$differences): void
    {
        if (is_string($expected)) {
            if (! $this->matchesPattern($expected, $actual)) {
                $differences[] = "{$at}: expected {$expected}, got ".json_encode($actual);
            }

            return;
        }
        if (is_object($expected)) {
            if (! is_object($actual)) {
                $differences[] = "{$at}: expected an object, got ".json_encode($actual);

                return;
            }
            foreach (get_object_vars($expected) as $key => $value) {
                if (! property_exists($actual, $key)) {
                    $differences[] = "{$at}.{$key}: missing, expected ".json_encode($value);
                    continue;
                }
                $this->compare($value, $actual->$key, "{$at}.{$key}", $subsequences, $differences);
            }
            foreach (get_object_vars($actual) as $key => $value) {
                if (! property_exists($expected, $key)) {
                    $differences[] = "{$at}.{$key}: unexpected, got ".json_encode($value);
                }
            }

            return;
        }
        if (is_array($expected)) {
            if (! is_array($actual)) {
                $differences[] = "{$at}: expected an array, got ".json_encode($actual);

                return;
            }
            if (in_array($at, $subsequences, true)) {
                $this->compareSubsequence($expected, $actual, $at, $subsequences, $differences);

                return;
            }
            if (count($expected) !== count($actual)) {
                $differences[] = "{$at}: expected ".count($expected).' items, got '.count($actual);
            }
            foreach ($expected as $index => $value) {
                if (array_key_exists($index, $actual)) {
                    $this->compare($value, $actual[$index], "{$at}[{$index}]", $subsequences, $differences);
                }
            }

            return;
        }
        if ($expected !== $actual) {
            $differences[] = "{$at}: expected ".json_encode($expected).', got '.json_encode($actual);
        }
    }

    /**
     * Compares a list that may have extra items: every expected item matches an item of the
     * answer, in order. Used for the lists that a build adds built-in connectors to, such as
     * `GET /connectors` and the `sources` of `refresh`, `copy-to-cabinet` and `detach`.
     */
    private function compareSubsequence(array $expected, array $actual, string $at, array $subsequences, array &$differences): void
    {
        $next = 0;
        foreach ($expected as $index => $value) {
            $found = false;
            for ($candidate = $next; $candidate < count($actual); $candidate++) {
                $scratch = [];
                $this->compare($value, $actual[$candidate], "{$at}[{$candidate}]", $subsequences, $scratch);
                if ($scratch === []) {
                    $found = true;
                    $next = $candidate + 1;
                    break;
                }
            }
            if (! $found) {
                $differences[] = "{$at}[{$index}]: no item of the answer matches ".json_encode($value);
            }
        }
    }

    /** Whether the answer is the kind of value that the pattern names. */
    private function matchesPattern(string $pattern, mixed $actual): bool
    {
        if (! is_string($actual)) {
            return $pattern === '<any>';
        }

        return match ($pattern) {
            '<any>' => true,
            '<id>' => strlen($actual) === 26 && ctype_alnum($actual),
            '<time>' => preg_match('/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/', $actual) === 1,
            '<url>' => str_starts_with($actual, 'http://') || str_starts_with($actual, 'https://'),
            '<hash>' => $actual !== '' && ctype_xdigit($actual),
            default => $pattern === $actual,
        };
    }
}
