import { Injectable, inject, signal, computed } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { Router } from '@angular/router';
import { Observable, tap, catchError, throwError, of } from 'rxjs';
import { environment } from '../../../environments/environment';
import {
  AuthTokensResponse,
  LoginRequest,
  PublicUser,
  RegisterRequest,
  UserProfile,
} from '../models/auth.model';

const ACCESS_TOKEN_KEY = 'mario_access_token';
const REFRESH_TOKEN_KEY = 'mario_refresh_token';

@Injectable({
  providedIn: 'root',
})
export class AuthService {
  private readonly http = inject(HttpClient);
  private readonly router = inject(Router);
  private readonly baseUrl = environment.apiBaseUrl;

  private readonly _currentUser = signal<PublicUser | null>(null);
  readonly currentUser = this._currentUser.asReadonly();
  readonly isAuthenticated = computed(() => this._currentUser() !== null);

  getAccessToken(): string | null {
    return localStorage.getItem(ACCESS_TOKEN_KEY);
  }

  getRefreshToken(): string | null {
    return localStorage.getItem(REFRESH_TOKEN_KEY);
  }

  login(payload: LoginRequest): Observable<AuthTokensResponse> {
    return this.http
      .post<AuthTokensResponse>(`${this.baseUrl}/auth/login`, payload)
      .pipe(tap((res) => this.handleAuthSuccess(res)));
  }

  register(payload: RegisterRequest): Observable<AuthTokensResponse> {
    return this.http
      .post<AuthTokensResponse>(`${this.baseUrl}/auth/register`, payload)
      .pipe(tap((res) => this.handleAuthSuccess(res)));
  }

  refresh(): Observable<AuthTokensResponse> {
    const refreshToken = this.getRefreshToken();
    if (!refreshToken) {
      return throwError(() => new Error('No refresh token available'));
    }

    return this.http
      .post<AuthTokensResponse>(`${this.baseUrl}/auth/refresh`, {
        refresh_token: refreshToken,
      })
      .pipe(
        tap((res) => this.handleAuthSuccess(res)),
        catchError((err) => {
          this.clearSession();
          return throwError(() => err);
        })
      );
  }

  loadMe(): Observable<PublicUser | null> {
    if (!this.getAccessToken()) {
      return of(null);
    }

    return this.http.get<PublicUser>(`${this.baseUrl}/users/me`).pipe(
      tap((user) => this._currentUser.set(user)),
      catchError(() => {
        this.clearSession();
        return of(null);
      })
    );
  }

  //Retrieve a user's public profile
  getUserProfile(userId: string): Observable<UserProfile> {
    return this.http.get<UserProfile>(`${this.baseUrl}/users/${userId}`);
  }

  logout(): void {
    const refreshToken = this.getRefreshToken();
    if (refreshToken) {
      this.http
        .post(`${this.baseUrl}/auth/logout`, { refresh_token: refreshToken })
        .subscribe({ error: () => {} });
    }
    this.clearSession();
    this.router.navigate(['/login']);
  }

  private handleAuthSuccess(res: AuthTokensResponse): void {
    localStorage.setItem(ACCESS_TOKEN_KEY, res.access_token);
    localStorage.setItem(REFRESH_TOKEN_KEY, res.refresh_token);
    this._currentUser.set(res.user);
  }

  clearSession(): void {
    localStorage.removeItem(ACCESS_TOKEN_KEY);
    localStorage.removeItem(REFRESH_TOKEN_KEY);
    this._currentUser.set(null);
  }
}
