export interface PublicUser {
  id: string;
  email: string;
  username: string;
  avatar_key: string;
  created_at?: string;
  updated_at?: string;
}

export interface AuthTokensResponse {
  access_token: string;
  refresh_token: string;
  expires_in: number;
  user: PublicUser;
}

export interface LoginRequest {
  email: string;
  password: string;
}

export interface RegisterRequest {
  email: string;
  username: string;
  password: string;
  avatar_key?: string;
}

export interface UserProfile {
  id: string;
  username: string;
  avatar_key: string;
}