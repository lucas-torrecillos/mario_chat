import { inject } from '@angular/core';
import { CanActivateFn, Router } from '@angular/router';
import { map } from 'rxjs';
import { AuthService } from '../services/auth.service';

export const authGuard: CanActivateFn = () => {
  const authService = inject(AuthService);
  const router = inject(Router);

  if (authService.isAuthenticated()) {
    return true;
  }

  if (authService.getAccessToken()) {
    return authService.loadMe().pipe(
      map((user) => (user ? true : router.createUrlTree(['/login'])))
    );
  }

  return router.createUrlTree(['/login']);
};
