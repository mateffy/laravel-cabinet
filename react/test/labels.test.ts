import { describe, expect, it } from 'vitest';
import { defaultLabels } from '../src/labels';

describe('defaultLabels', () => {
  it('makes the texts that take values', () => {
    const labels = defaultLabels;
    expect(labels.kindName('pdf')).toBe('pdf');
    expect(labels.noMatch('logo')).toBe('Nothing here matches “logo”.');
    expect(labels.actionsFor('logo.png')).toBe('Actions for logo.png');
    expect(labels.deleteOne('logo.png')).toBe('Delete “logo.png”?');
    expect(labels.deleteMany(3)).toBe('Delete 3 items?');
    expect(labels.referenceTitle('listing', '7')).toBe('listing 7');
    expect(labels.role('cover')).toBe('cover');
    expect(labels.uploading('logo.png')).toBe('Uploading logo.png');
    expect(labels.cancelUpload('logo.png')).toBe('Cancel logo.png');
    expect(labels.remove('logo.png')).toBe('Remove logo.png');
    expect(labels.lastSynced('1 Dec 2026')).toBe('Synced 1 Dec 2026');
    expect(labels.continueTo('Dropbox')).toBe('Continue to Dropbox');
  });

  it('changes the plural titles for one item', () => {
    expect(defaultLabels.moveTitle(1)).toBe('Move 1 item');
    expect(defaultLabels.moveTitle(2)).toBe('Move 2 items');
    expect(defaultLabels.duplicateTitle(1)).toBe('Duplicate 1 file');
    expect(defaultLabels.duplicateTitle(2)).toBe('Duplicate 2 files');
    expect(defaultLabels.copyToCabinetTitle(1)).toBe('Copy 1 file to cabinet');
    expect(defaultLabels.copyToCabinetTitle(2)).toBe('Copy 2 files to cabinet');
    expect(defaultLabels.useTitle(1)).toBe('Add 1 file to a folder');
    expect(defaultLabels.useTitle(2)).toBe('Add 2 files to a folder');
  });

  it('names every sync state and connection state', () => {
    expect(defaultLabels.syncState('pending')).toBe('Copying');
    expect(defaultLabels.syncState('ready')).toBe('Synced');
    expect(defaultLabels.syncState('missing')).toBe('Missing');
    expect(defaultLabels.syncState('failed')).toBe('Sync failed');
    expect(defaultLabels.connectionState('active')).toBe('Active');
    expect(defaultLabels.connectionState('failed')).toBe('Failed');
    expect(defaultLabels.connectionState('disconnected')).toBe('Disconnected');
  });

  it('counts the picked entries, with a limit only when there is one', () => {
    expect(defaultLabels.selected(1, undefined)).toBe('1 selected');
    expect(defaultLabels.selected(1, 1)).toBe('1 selected');
    expect(defaultLabels.selected(3, 10)).toBe('3 selected · up to 10');
  });
});
