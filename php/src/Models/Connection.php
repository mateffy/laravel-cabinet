<?php

namespace Cabinet\Models;

use Cabinet\Cabinet;
use Cabinet\Casts\Json;
use Cabinet\Connectors\Capability;
use Cabinet\Connectors\Connector;
use Cabinet\Connectors\Credentials;
use Cabinet\Connectors\SyncPolicy;
use Cabinet\Events\ConnectionFailed;
use Cabinet\Exceptions\UnknownConnector;
use Cabinet\FolderPath;
use Cabinet\Rules;
use Illuminate\Database\Eloquent\Concerns\HasUlids;
use Illuminate\Database\Eloquent\Relations\HasMany;

/**
 * One account of one connector, such as a SharePoint site, shown in a mount folder. Its
 * credentials are encrypted and never go to the browser.
 *
 * @property string $id
 * @property string $connector
 * @property string $name
 * @property string $mount
 * @property array $config
 * @property string|null $credentials
 * @property array|null $rules
 * @property array $policy
 * @property string $state
 * @property string|null $error
 * @property string|null $cursor
 * @property \Illuminate\Support\Carbon|null $synced_at
 */
class Connection extends Model
{
    use HasUlids;

    protected $table = 'cabinet_connections';

    protected $hidden = ['credentials'];

    /** The decrypted credentials, or `null` before they are read. */
    private ?array $decrypted = null;

    protected function casts(): array
    {
        return [
            'config' => Json::class.':object',
            'rules' => Json::class.':object',
            'policy' => Json::class.':object',
            'synced_at' => 'datetime',
        ];
    }

    protected static function booted(): void
    {
        static::creating(function (Connection $connection) {
            $connection->config ??= [];
            $connection->policy ??= SyncPolicy::default()->toArray();
            $connection->state ??= 'active';
        });
    }

    // Queries and relations.

    /** The connections that the sync reads. */
    public function scopeActive(\Illuminate\Database\Eloquent\Builder $query): void
    {
        $query->where('state', 'active');
    }

    /**
     * The connection whose mount is `path` or holds it, when there is one.
     */
    public static function forPath(FolderPath $path): ?self
    {
        foreach (static::query()->orderBy('mount')->get() as $connection) {
            if ($path->isWithin($connection->mountPath())) {
                return $connection;
            }
        }

        return null;
    }

    /** @return HasMany<Entry, $this> */
    public function entries(): HasMany
    {
        return $this->hasMany(Entry::class);
    }

    // What the connection is.

    public function mountPath(): FolderPath
    {
        return FolderPath::parse($this->mount);
    }

    /** The connector that this connection uses. */
    public function connector(): Connector
    {
        return app(Cabinet::class)->connectorNamed($this->connector);
    }

    /** The rules of the mount. A connection without rules accepts anything. */
    public function rules(): Rules
    {
        return Rules::fromArray($this->rules) ?? new Rules;
    }

    public function policy(): SyncPolicy
    {
        return SyncPolicy::fromArray($this->policy);
    }

    /** The URL of the thumbnail of a remote item, when the connector has thumbnails. */
    public function thumbnailUrl(string $itemId, ?int $size = null): ?string
    {
        if (! in_array(Capability::Thumbnails, $this->connector()->capabilities(), true)) {
            return null;
        }
        $url = Entry::apiUrl("connections/{$this->id}/thumbnails/".rawurlencode($itemId));

        return $size === null ? $url : "{$url}?size={$size}";
    }

    // Credentials.

    /** @return array<string, mixed> */
    public function credentials(): array
    {
        if ($this->decrypted === null) {
            $stored = $this->credentials;
            $this->decrypted = is_string($stored) && $stored !== '' ? Credentials::decrypt($stored) : [];
        }

        return $this->decrypted;
    }

    /** @param  array<string, mixed>  $credentials */
    public function putCredentials(array $credentials): void
    {
        $this->decrypted = $credentials;
        $this->credentials = Credentials::encrypt($credentials);
        $this->save();
    }

    // State.

    /** Records a failed connection, such as a failed sign-in. */
    public function markFailed(string $error): void
    {
        $this->state = 'failed';
        $this->error = $error;
        $this->save();
        event(new ConnectionFailed($this, $error));
    }

    /** Records a connection that works again. */
    public function markActive(): void
    {
        $this->state = 'active';
        $this->error = null;
        $this->save();
    }

    /** The connection as the HTTP API gives it: `ConnectionData`. It never has credentials. */
    public function data(): array
    {
        try {
            $capabilities = array_map(fn (Capability $capability) => $capability->value, $this->connector()->capabilities());
        } catch (UnknownConnector) {
            $capabilities = [];
        }

        return [
            'id' => $this->id,
            'connector' => $this->connector,
            'name' => $this->name,
            'mount' => $this->mount,
            'state' => $this->state,
            'error' => $this->error,
            'synced_at' => Entry::iso($this->synced_at),
            'policy' => $this->policy()->toArray(),
            'rules' => $this->rules === null ? null : $this->rules()->toArray(),
            'capabilities' => $capabilities,
        ];
    }
}
