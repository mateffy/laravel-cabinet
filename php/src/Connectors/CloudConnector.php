<?php

namespace Cabinet\Connectors;

use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Models\Connection;
use Illuminate\Http\Client\Response;
use Illuminate\Support\Facades\Http;

/**
 * A connector of a cloud provider: it uses the framework's HTTP client, signs every request with
 * the access token of the connection, refreshes an expired token, and turns a failure into a
 * {@see RemoteFailed}. The provider-specific JSON stays in the subclass, so it is testable with
 * `Http::fake()`.
 */
abstract class CloudConnector extends BaseConnector
{
    /** The base URL of the API, such as `https://graph.microsoft.com/v1.0`. */
    abstract protected function baseUrl(): string;

    /** The scopes to ask for, such as `files.metadata.read files.content.read`. `null` for a provider that does not take them. */
    protected function scope(): ?string
    {
        return null;
    }

    /** The token endpoint, such as `https://oauth2.googleapis.com/token`. */
    abstract protected function tokenUrl(): string;

    /** The access token of the connection. */
    protected function token(Connection $connection): string
    {
        $credentials = $this->credentials($connection);
        $token = $credentials['access_token'] ?? null;
        if (! is_string($token) || $token === '') {
            throw new RemoteFailed("the connection `{$connection->name}` is not signed in", authentication: true);
        }

        return $token;
    }

    /** A GET request with the access token of the connection. */
    protected function get(Connection $connection, string $url, array $query = []): Response
    {
        return $this->send($connection, 'GET', $url, $query === [] ? [] : ['query' => $query]);
    }

    /** A POST request with a JSON body and the access token of the connection. */
    protected function postJson(Connection $connection, string $url, array $body = []): Response
    {
        return $this->send($connection, 'POST', $url, ['json' => $body]);
    }

    /**
     * Sends a request. A 401 refreshes the token once and tries again; another failure is a
     * {@see RemoteFailed}.
     */
    protected function send(Connection $connection, string $method, string $url, array $options = []): Response
    {
        $response = $this->request($connection)->send($method, $url, $options);
        if ($response->status() === 401 && $this instanceof SupportsOauth) {
            $refreshed = $this->refresh($connection->credentials());
            if ($refreshed !== null) {
                $connection->putCredentials($refreshed);
                $response = $this->request($connection)->send($method, $url, $options);
            }
        }
        if ($response->failed()) {
            $this->fail($connection, $response);
        }

        return $response;
    }

    protected function request(Connection $connection): \Illuminate\Http\Client\PendingRequest
    {
        return Http::baseUrl($this->baseUrl())
            ->withToken($this->token($connection))
            ->acceptJson()
            ->timeout(30);
    }

    /** Turns a failed response into a {@see RemoteFailed}. */
    protected function fail(Connection $connection, Response $response): never
    {
        $status = $response->status();
        $message = $this->errorText($response);
        if ($status === 401 || $status === 403) {
            throw new RemoteFailed("the connection `{$connection->name}` is not allowed: {$message}", authentication: true);
        }
        if ($status === 404) {
            throw new RemoteFailed($message, missing: true);
        }
        throw new RemoteFailed($message);
    }

    /** The message of a failed response, from the JSON of the provider when it has one. */
    protected function errorText(Response $response): string
    {
        $body = $response->json();
        if (is_array($body)) {
            $summary = $body['error_summary'] ?? null;
            if (is_string($summary) && $summary !== '') {
                return $summary;
            }
            $message = $body['error']['message'] ?? $body['error_description'] ?? $body['error'] ?? null;
            if (is_string($message) && $message !== '') {
                return $message;
            }
        }
        $text = trim(substr($response->body(), 0, 300));

        return $text === '' ? 'the request failed' : $text;
    }

    /** A JSON body, or an empty array when the provider gave none. */
    protected function json(Connection $connection, string $url, array $query = []): array
    {
        $body = $this->get($connection, $url, $query)->json();

        return is_array($body) ? $body : [];
    }

    /** The JSON body of a POST, or an empty array when the provider gave none. */
    protected function post(Connection $connection, string $url, array $body = []): array
    {
        $json = $this->postJson($connection, $url, $body)->json();

        return is_array($json) ? $json : [];
    }

    // OAuth, shared by the providers.

    public function expired(array $credentials): bool
    {
        $expires = $credentials['expires_at'] ?? null;

        return ! is_numeric($expires) || time() >= ((int) $expires) - 60;
    }

    public function refresh(array $credentials): ?array
    {
        $refresh = $credentials['refresh_token'] ?? null;
        if (! is_string($refresh) || $refresh === '') {
            return null;
        }
        $form = ['grant_type' => 'refresh_token', 'refresh_token' => $refresh];
        $scope = $this->scope();
        if ($scope !== null) {
            $form['scope'] = $scope;
        }

        return $this->requestToken($form + $this->tokenFields(), $credentials);
    }

    /** Extra form fields of a token request, such as a client ID. */
    protected function tokenFields(): array
    {
        return [];
    }

    /** Headers of a token request, such as Dropbox's Basic authentication. */
    protected function tokenHeaders(): array
    {
        return [];
    }

    /**
     * Asks the provider for a token and turns the answer into credentials.
     *
     * @param  array<string, mixed>  $form
     * @param  array<string, mixed>  $previous
     * @return array<string, mixed>
     */
    protected function requestToken(array $form, array $previous = []): array
    {
        $response = Http::asForm()
            ->withHeaders($this->tokenHeaders())
            ->acceptJson()
            ->timeout(30)
            ->post($this->tokenUrl(), $form + $this->tokenFields());
        if ($response->failed()) {
            throw new RemoteFailed('the sign-in failed: '.$this->errorText($response), authentication: true);
        }
        $body = $response->json();
        if (! is_array($body) || ! is_string($body['access_token'] ?? null)) {
            throw new RemoteFailed('the sign-in gave no access token', authentication: true);
        }

        return [
            'access_token' => $body['access_token'],
            'refresh_token' => $body['refresh_token'] ?? ($previous['refresh_token'] ?? null),
            'expires_at' => time() + (int) ($body['expires_in'] ?? 3600),
        ];
    }
}
