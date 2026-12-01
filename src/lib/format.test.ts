import { describe, expect, it } from 'vitest';
import { formatBytes, formatPercent, formatRate, formatUptime, shortDeviceId, slugifyFolderId } from './format';

describe('format helpers', () => {
  it('formats bytes with binary units', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(1536)).toBe('1.5 KiB');
    expect(formatBytes(5 * 1024 ** 3)).toBe('5.0 GiB');
  });
  it('formats rates and percentages', () => {
    expect(formatRate(1024)).toBe('1.0 KiB/s');
    expect(formatPercent(50)).toBe('50%');
  });
  it('formats human uptime', () => {
    expect(formatUptime(90)).toBe('1m');
    expect(formatUptime(90000)).toBe('1d 1h');
  });
  it('normalizes folder IDs conservatively', () => {
    expect(slugifyFolderId('Family Photos 2026!')).toBe('family-photos-2026');
    expect(slugifyFolderId('---')).toBe('shared-folder');
  });
  it('compacts device IDs without removing edge context', () => {
    const id = 'ABCDEFG-HIJKLMN-OPQRSTU-VWXYZAB-CDEFGHI-JKLMNOP-QRSTUVW-XYZABCD';
    expect(shortDeviceId(id)).toBe('ABCDEFG…ZABCD');
    expect(shortDeviceId('short')).toBe('short');
  });
});
