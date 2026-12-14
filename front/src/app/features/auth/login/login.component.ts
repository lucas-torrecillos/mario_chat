import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { finalize } from 'rxjs';
import { AuthService } from '../../../core/services/auth.service';

@Component({
  selector: 'app-login',
  standalone: true,
  imports: [FormsModule, RouterLink],
  styleUrl: './login.component.css',
  template: `
    <div class="top-brand">
      <span class="brand-badge" aria-hidden="true">M</span>
      <span>Mario Chat</span>
    </div>

    <section class="auth-card">
      <header class="card-header">
        <h1>Ha, te revoilà !</h1>
        <p class="subtitle">Nous sommes si heureux de te revoir !</p>
      </header>

      <form class="auth-form" (ngSubmit)="onSubmit()">
        <div class="form-field">
          <label for="login-email">
            E-MAIL <span class="required">*</span>
          </label>
          <input
            id="login-email"
            type="email"
            name="email"
            [(ngModel)]="email"
            required
          />
        </div>

        <div class="form-field">
          <label for="login-password">
            MOT DE PASSE <span class="required">*</span>
          </label>
          <input
            id="login-password"
            type="password"
            name="password"
            [(ngModel)]="password"
            required
          />
        </div>

        @if (errorMessage()) {
          <p class="error-msg" role="alert">{{ errorMessage() }}</p>
        }

        <button class="submit-btn" type="submit" [disabled]="loading()">
          {{ loading() ? 'Connexion...' : 'Connexion' }}
        </button>
      </form>

      <p class="register-link">
        Besoin d'un compte ? <a routerLink="/register">S'inscrire</a>
      </p>
    </section>
  `,
})
export class LoginComponent {
  private readonly authService = inject(AuthService);
  private readonly router = inject(Router);

  email = '';
  password = '';
  readonly loading = signal(false);
  readonly errorMessage = signal<string | null>(null);

  onSubmit(): void {
    if (!this.email || !this.password) {
      this.errorMessage.set('Veuillez renseigner votre email et votre mot de passe.');
      return;
    }

    this.loading.set(true);
    this.errorMessage.set(null);

    this.authService
      .login({ email: this.email, password: this.password })
      .pipe(finalize(() => this.loading.set(false)))
      .subscribe({
        next: () => this.router.navigate(['/profile']),
        error: (err) => {
          this.errorMessage.set(
            err?.error?.message ?? 'Identifiants invalides ou serveur indisponible.'
          );
        },
      });
  }
}
