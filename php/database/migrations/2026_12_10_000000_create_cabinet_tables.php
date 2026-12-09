<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/**
 * The tables of cabinet 2. The Rust crate has a migration with the same name, so the app that
 * migrates first records it, and the other app skips it. Each table is made only when it does
 * not exist.
 */
return new class extends Migration
{
    public function getConnection(): ?string
    {
        return config('cabinet.connection') ?: null;
    }

    public function up(): void
    {
        $schema = Schema::connection($this->getConnection());

        $this->create($schema, 'cabinet_meta', function (Blueprint $table) {
            $table->string('key', 64)->primary();
            $table->text('value');
        });

        $this->create($schema, 'cabinet_folders', function (Blueprint $table) {
            $table->string('path', 512)->primary();
            $table->string('parent', 512)->index();
            $table->string('name', 255);
            $table->json('rules')->nullable();
            $table->bigInteger('created_at');
            $table->bigInteger('updated_at');
        });

        $this->create($schema, 'cabinet_entries', function (Blueprint $table) {
            $table->string('id', 26)->primary();
            $table->string('folder', 512);
            $table->string('name', 255);
            $table->string('kind', 16);
            $table->string('source', 32);
            $table->bigInteger('position')->default(0);
            $table->string('disk', 64)->nullable();
            $table->string('path', 1024)->nullable();
            $table->string('mime', 255)->nullable();
            $table->bigInteger('size')->nullable();
            $table->string('checksum', 64)->nullable()->index();
            $table->json('variants')->nullable();
            $table->string('external_id', 512)->nullable();
            $table->string('connection_id', 26)->nullable();
            $table->string('version', 255)->nullable();
            $table->string('sync_state', 16)->nullable()->index();
            $table->bigInteger('synced_at')->nullable();
            $table->json('policy')->nullable();
            $table->string('record_type', 64)->nullable();
            $table->string('record_key', 191)->nullable();
            $table->json('metadata');
            $table->bigInteger('created_at');
            $table->bigInteger('updated_at');

            $table->index(['folder', 'position']);
            $table->index(['source', 'external_id']);
            $table->unique(['connection_id', 'external_id']);
            $table->index(['record_type', 'record_key']);
        });

        $this->create($schema, 'cabinet_references', function (Blueprint $table) {
            $table->string('id', 26)->primary();
            $table->string('entry_id', 26)->index();
            $table->string('model_type', 64);
            $table->string('model_key', 191);
            $table->string('role', 64);
            $table->integer('position');
            $table->bigInteger('created_at');
            $table->bigInteger('updated_at');

            $table->unique(['model_type', 'model_key', 'role', 'entry_id']);
            $table->index(['model_type', 'model_key', 'role', 'position']);
            $table->foreign('entry_id')->references('id')->on('cabinet_entries')->cascadeOnDelete();
        });

        $this->create($schema, 'cabinet_connections', function (Blueprint $table) {
            $table->string('id', 26)->primary();
            $table->string('connector', 32);
            $table->string('name', 255);
            $table->string('mount', 512)->unique();
            $table->string('owner_type', 64)->nullable();
            $table->string('owner_key', 191)->nullable();
            $table->json('config');
            $table->text('credentials')->nullable();
            $table->json('rules')->nullable();
            $table->json('policy');
            $table->string('state', 16);
            $table->text('error')->nullable();
            $table->text('cursor')->nullable();
            $table->bigInteger('synced_at')->nullable();
            $table->bigInteger('created_at');
            $table->bigInteger('updated_at');
        });

        DB::connection($this->getConnection())->table('cabinet_meta')->insertOrIgnore([
            'key' => 'schema_version',
            'value' => '2',
        ]);
    }

    public function down(): void
    {
        $schema = Schema::connection($this->getConnection());
        foreach (['cabinet_references', 'cabinet_connections', 'cabinet_entries', 'cabinet_folders', 'cabinet_meta'] as $table) {
            $schema->dropIfExists($table);
        }
    }

    private function create(\Illuminate\Database\Schema\Builder $schema, string $name, Closure $columns): void
    {
        if ($schema->hasTable($name)) {
            return;
        }
        $schema->create($name, function (Blueprint $table) use ($columns) {
            $table->charset = 'utf8mb4';
            // Binary: paths and external IDs are case-sensitive, so `Images` and `images` must be two
            // folders on MySQL and MariaDB too (specification section 4.1).
            $table->collation = 'utf8mb4_bin';
            $columns($table);
        });
    }
};
