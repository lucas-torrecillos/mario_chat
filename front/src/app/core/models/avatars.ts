export interface AvatarOption {
  key: string;
  label: string;
  src: string;
}

export const AVATAR_OPTIONS: AvatarOption[] = [
  { key: 'mario_default', label: 'Mario', src: '/avatars/Mario.png' },
  { key: 'luigi', label: 'Luigi', src: '/avatars/Luigi.png' },
  { key: 'peach', label: 'Peach', src: '/avatars/Peach.jpg' },
  { key: 'toad', label: 'Toad', src: '/avatars/Toad.jpeg' },
];

const DEFAULT_AVATAR: AvatarOption = AVATAR_OPTIONS[0];

export function getAvatarByKey(key?: string | null): AvatarOption {
  if (!key) {
    return DEFAULT_AVATAR;
  }
  return AVATAR_OPTIONS.find((item) => item.key === key) ?? DEFAULT_AVATAR;
}
