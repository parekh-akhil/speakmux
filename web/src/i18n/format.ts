/**
 * Numbers and times in the words of the active language, through Intl.
 */
import { i18n } from '@lingui/core';
import { codeOf } from './languages';

/** A duration in seconds, such as "4.2 seconds" or "0.84 seconds". */
export function seconds(value: number): string {
  return new Intl.NumberFormat(i18n.locale, {
    style: 'unit',
    unit: 'second',
    unitDisplay: 'long',
    maximumFractionDigits: value < 10 ? 2 : 1,
  }).format(value);
}

/** A clip length as minutes and seconds, such as "0:04". */
export function clock(totalSeconds: number): string {
  const whole = Math.max(0, Math.round(totalSeconds));
  const minutes = Math.floor(whole / 60);
  const rest = String(whole % 60).padStart(2, '0');
  return `${minutes}:${rest}`;
}

/** A whole number with the separators of the language. */
export function count(value: number): string {
  return new Intl.NumberFormat(i18n.locale).format(value);
}

/** Names as a list in the words of the language, such as "a, b and c". */
export function listed(names: string[]): string {
  return new Intl.ListFormat(i18n.locale, { type: 'conjunction' }).format(names);
}

/** A share from 0 to 1 as a percentage, such as "12%". */
export function percent(value: number): string {
  return new Intl.NumberFormat(i18n.locale, { style: 'percent', maximumFractionDigits: 0 }).format(
    value,
  );
}

/** A size on a disk, such as "564 MB" or "1.8 GB"; a megabyte is a million bytes. */
export function size(bytes: number): string {
  const large = bytes >= 1e9;
  return new Intl.NumberFormat(i18n.locale, {
    style: 'unit',
    unit: large ? 'gigabyte' : 'megabyte',
    maximumFractionDigits: large ? 1 : 0,
  }).format(bytes / (large ? 1e9 : 1e6));
}

/** How long a call took, from milliseconds: "840 milliseconds" or "1.2 seconds". */
export function took(milliseconds: number): string {
  if (milliseconds < 1000) {
    return new Intl.NumberFormat(i18n.locale, {
      style: 'unit',
      unit: 'millisecond',
      unitDisplay: 'long',
      maximumFractionDigits: 0,
    }).format(milliseconds);
  }
  return seconds(milliseconds / 1000);
}

/** The name of a language in the page's language, from a code or a name. */
export function languageName(language: string): string {
  const code = codeOf(language);
  try {
    const names = new Intl.DisplayNames([i18n.locale], { type: 'language' });
    return names.of(code) ?? language;
  } catch {
    return language;
  }
}

/** A time of day in the language's way, such as "14:05" or "2:05 PM". */
export function timeOfDay(unixSeconds: number): string {
  return new Intl.DateTimeFormat(i18n.locale, { timeStyle: 'short' }).format(
    new Date(unixSeconds * 1000),
  );
}

/** How far away a time is, from now, such as "in 3 minutes". */
export function fromNow(unixSeconds: number, nowSeconds: number): string {
  const left = unixSeconds - nowSeconds;
  const format = new Intl.RelativeTimeFormat(i18n.locale, { numeric: 'auto' });
  if (Math.abs(left) < 60) return format.format(Math.round(left), 'second');
  if (Math.abs(left) < 3600) return format.format(Math.round(left / 60), 'minute');
  return format.format(Math.round(left / 3600), 'hour');
}

/**
 * An amount in US dollars. A small amount keeps three significant digits,
 * such as "$0.000792", so that it never reads as zero.
 */
export function dollars(value: number): string {
  const small = value > 0 && value < 0.01;
  return new Intl.NumberFormat(i18n.locale, {
    style: 'currency',
    currency: 'USD',
    ...(small
      ? { maximumSignificantDigits: 3 }
      : { minimumFractionDigits: 2, maximumFractionDigits: 2 }),
  }).format(value);
}

/** An amount in Indian rupees, such as "₹92.37". */
export function rupees(value: number): string {
  return new Intl.NumberFormat(i18n.locale, {
    style: 'currency',
    currency: 'INR',
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(value);
}

/** A date written `YYYY-MM-DD`, in the language's way, such as "11 Dec 2026". */
export function day(isoDate: string): string {
  const [year, month, date] = isoDate.split('-').map(Number);
  if (!year || !month || !date) return isoDate;
  return new Intl.DateTimeFormat(i18n.locale, { dateStyle: 'medium', timeZone: 'UTC' }).format(
    new Date(Date.UTC(year, month - 1, date)),
  );
}

/** A moment in seconds since 1970, as its date and time of day. */
export function moment(unixSeconds: number): string {
  return new Intl.DateTimeFormat(i18n.locale, { dateStyle: 'medium', timeStyle: 'short' }).format(
    new Date(unixSeconds * 1000),
  );
}

/** A day that starts at `unixSeconds`, as a short date such as "Dec 19". */
export function shortDay(unixSeconds: number): string {
  return new Intl.DateTimeFormat(i18n.locale, { month: 'short', day: 'numeric' }).format(
    new Date(unixSeconds * 1000),
  );
}

/** A day in UTC, from the second it starts at, as `shortDay` writes it. */
export function utcDay(unixSeconds: number): string {
  return new Intl.DateTimeFormat(i18n.locale, {
    month: 'short',
    day: 'numeric',
    timeZone: 'UTC',
  }).format(new Date(unixSeconds * 1000));
}
