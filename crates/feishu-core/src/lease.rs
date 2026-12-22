use crate::error::{FsError, FsResult};
use crate::fixed::Fixed;
use crate::model::{Ifrs16PeriodRow, Ifrs16ScheduleOutput};

pub fn ifrs16_schedule(
    payment: Fixed,
    periods: i32,
    discount_rate: Fixed,
    initial_direct_cost: Fixed,
    lease_incentive: Fixed,
    payment_timing: &str,
) -> FsResult<Ifrs16ScheduleOutput> {
    if payment <= Fixed::ZERO {
        return Err(FsError::new("payment must be strictly positive"));
    }
    if periods < 1 || periods > 600 {
        return Err(FsError::new("periods must be between 1 and 600"));
    }
    if discount_rate.is_negative() {
        return Err(FsError::new("discount_rate must be non-negative"));
    }
    if initial_direct_cost.is_negative() || lease_incentive.is_negative() {
        return Err(FsError::new(
            "initial_direct_cost and lease_incentive must be non-negative",
        ));
    }

    let timing = payment_timing.trim().to_ascii_lowercase();
    let is_advance = match timing.as_str() {
        "arrears" => false,
        "advance" => true,
        _ => {
            return Err(FsError::new(format!(
                "invalid payment_timing '{}' (expected 'arrears' or 'advance')",
                payment_timing
            )));
        }
    };

    let p_f = payment.to_f64();
    let r_f = discount_rate.to_f64();
    let n = periods as usize;

    // Exact PV of lease payments
    let pv_f = if r_f == 0.0 {
        p_f * (periods as f64)
    } else if is_advance {
        p_f + p_f * (1.0 - (1.0 + r_f).powi(-(periods - 1))) / r_f
    } else {
        p_f * (1.0 - (1.0 + r_f).powi(-periods)) / r_f
    };

    let initial_liability = Fixed::from_f64_checked(pv_f)?;
    let initial_rou = initial_liability
        .checked_add(initial_direct_cost)?
        .checked_sub(lease_incentive)?;
    if initial_rou.is_negative() {
        return Err(FsError::new(
            "initial ROU asset cannot be negative (lease_incentive exceeds liability + initial_direct_cost)",
        ));
    }

    let base_dep = initial_rou.checked_div(Fixed::from_int(periods as i64))?;
    let mut schedule = Vec::with_capacity(n);
    let mut liab = initial_liability;
    let mut rou = initial_rou;
    let mut total_payments = Fixed::ZERO;
    let mut total_interest = Fixed::ZERO;
    let mut total_principal = Fixed::ZERO;
    let mut total_depreciation = Fixed::ZERO;

    for t in 1..=periods {
        let open_liab = liab;
        let (interest, principal, close_liab) = if !is_advance {
            // Ordinary annuity (arrears): interest accrues on opening balance, then payment reduces it
            if t == periods {
                // Final period absorbs any 10^-6 rounding drift so ending liability is strictly 0
                let prin = open_liab;
                let intr = payment.checked_sub(prin)?;
                (intr, prin, Fixed::ZERO)
            } else {
                let intr = open_liab.checked_mul(discount_rate)?;
                let prin = payment.checked_sub(intr)?;
                let close = open_liab.checked_sub(prin)?;
                (intr, prin, close)
            }
        } else {
            // Annuity due (advance): payment at start of period; interest accrues on post-payment balance
            if t == periods {
                // Final period: opening balance equals payment (ensured by period N-1 absorption)
                let prin = open_liab;
                let intr = Fixed::ZERO;
                (intr, prin, Fixed::ZERO)
            } else if t == periods - 1 {
                // Absorb any 10^-6 rounding drift in period N-1 interest so opening of period N == payment
                let after_pay = open_liab.checked_sub(payment)?;
                let intr = payment.checked_sub(after_pay)?;
                let close = after_pay.checked_add(intr)?;
                let prin = open_liab.checked_sub(close)?;
                (intr, prin, close)
            } else {
                let after_pay = open_liab.checked_sub(payment)?;
                let intr = after_pay.checked_mul(discount_rate)?;
                let close = after_pay.checked_add(intr)?;
                let prin = open_liab.checked_sub(close)?;
                (intr, prin, close)
            }
        };

        let dep = if t == periods { rou } else { base_dep };
        let close_rou = rou.checked_sub(dep)?;

        total_payments = total_payments.checked_add(payment)?;
        total_interest = total_interest.checked_add(interest)?;
        total_principal = total_principal.checked_add(principal)?;
        total_depreciation = total_depreciation.checked_add(dep)?;
        liab = close_liab;
        rou = close_rou;

        schedule.push(Ifrs16PeriodRow {
            period: t,
            opening_liability: open_liab,
            payment,
            interest_expense: interest,
            principal_reduction: principal,
            closing_liability: close_liab,
            rou_depreciation: dep,
            closing_rou: close_rou,
        });
    }

    let liability_conserved = liab.is_zero()
        && total_principal == initial_liability
        && total_interest.checked_add(total_principal)? == total_payments;
    let rou_conserved = rou.is_zero() && total_depreciation == initial_rou;

    Ok(Ifrs16ScheduleOutput {
        payment,
        periods,
        discount_rate,
        payment_timing: timing,
        initial_lease_liability: initial_liability,
        initial_rou_asset: initial_rou,
        total_payments,
        total_interest,
        total_principal,
        total_depreciation,
        ending_liability: liab,
        ending_rou: rou,
        liability_conserved,
        rou_conserved,
        schedule,
    })
}
