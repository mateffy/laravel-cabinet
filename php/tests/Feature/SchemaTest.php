<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;
use PHPUnit\Framework\Attributes\Test;

final class SchemaTest extends TestCase
{
    #[Test]
    public function the_migration_makes_the_tables_of_the_specification(): void
    {
        $this->assertSame(['key', 'value'], Schema::getColumnListing('cabinet_meta'));
        $this->assertSame('2', DB::table('cabinet_meta')->where('key', 'schema_version')->value('value'));
        $this->assertSame(['path', 'parent', 'name', 'rules', 'created_at', 'updated_at'], Schema::getColumnListing('cabinet_folders'));
        $this->assertSame([
            'id', 'folder', 'name', 'kind', 'source', 'position', 'disk', 'path', 'mime', 'size', 'checksum', 'variants',
            'external_id', 'connection_id', 'version', 'sync_state', 'synced_at', 'policy', 'record_type', 'record_key',
            'metadata', 'created_at', 'updated_at',
        ], Schema::getColumnListing('cabinet_entries'));
        $this->assertSame(['id', 'entry_id', 'model_type', 'model_key', 'role', 'position', 'created_at', 'updated_at'], Schema::getColumnListing('cabinet_references'));
        $this->assertSame([
            'id', 'connector', 'name', 'mount', 'owner_type', 'owner_key', 'config', 'credentials', 'rules', 'policy',
            'state', 'error', 'cursor', 'synced_at', 'created_at', 'updated_at',
        ], Schema::getColumnListing('cabinet_connections'));
    }

    #[Test]
    public function the_indexes_have_the_default_names(): void
    {
        $indexes = collect(Schema::getIndexes('cabinet_entries'))->mapWithKeys(fn ($index) => [$index['name'] => [$index['columns'], $index['unique']]]);
        $this->assertEquals([['folder', 'position'], false], $indexes['cabinet_entries_folder_position_index']);
        $this->assertEquals([['source', 'external_id'], false], $indexes['cabinet_entries_source_external_id_index']);
        $this->assertEquals([['connection_id', 'external_id'], true], $indexes['cabinet_entries_connection_id_external_id_unique']);
        $this->assertEquals([['record_type', 'record_key'], false], $indexes['cabinet_entries_record_type_record_key_index']);
        $this->assertEquals([['sync_state'], false], $indexes['cabinet_entries_sync_state_index']);
        $this->assertEquals([['checksum'], false], $indexes['cabinet_entries_checksum_index']);
        $references = collect(Schema::getIndexes('cabinet_references'))->pluck('name')->all();
        $this->assertContains('cabinet_references_model_type_model_key_role_entry_id_unique', $references);
        $this->assertContains('cabinet_references_model_type_model_key_role_position_index', $references);
        $this->assertContains('cabinet_references_entry_id_index', $references);
        $this->assertSame('cabinet_entries', Schema::getForeignKeys('cabinet_references')[0]['foreign_table']);
        $this->assertSame('cascade', Schema::getForeignKeys('cabinet_references')[0]['on_delete']);
        $this->assertContains('cabinet_connections_mount_unique', collect(Schema::getIndexes('cabinet_connections'))->pluck('name')->all());
    }

    #[Test]
    public function the_migration_skips_tables_that_exist(): void
    {
        $migration = require __DIR__.'/../../database/migrations/2026_12_10_000000_create_cabinet_tables.php';
        DB::table('cabinet_meta')->where('key', 'schema_version')->update(['value' => '2']);
        $migration->up();
        $this->assertSame(1, DB::table('cabinet_meta')->count());
    }

    #[Test]
    public function the_column_types_match(): void
    {
        $types = collect(Schema::getColumns('cabinet_entries'))->mapWithKeys(fn ($column) => [$column['name'] => [$column['type_name'], $column['nullable']]]);
        $this->assertSame(['varchar', false], $types['id']);
        $this->assertSame(['integer', false], $types['created_at']);
        $this->assertSame(['integer', false], $types['position']);
        $this->assertSame(['text', false], $types['metadata']);
        $this->assertSame(['varchar', true], $types['checksum']);
    }
}
