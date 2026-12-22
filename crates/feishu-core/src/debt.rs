use crate::error::{FsError, FsResult};
use crate::fixed::Fixed;
use crate::model::{
    BondPricingOutput, BondYtmOutput, RevolverCostOutput, RevolverDrawInput, RevolverSegmentRow,
};

fn validate_freq(freq: i32) -> FsResult<()> {
    match freq {
        1 | 2 | 4 | 12 => Ok(()),
        _ => Err(FsError::new(format!(
            "unsupported compounding frequency {} (expected 1, 2, 4, or 12)",
            freq
        ))),
    }
}

fn eval_bond_price_and_deriv(face: f64, coupon_rate: f64, ytm: f64, periods: i32, freq: i32) -> (f64, f64) {
    let f = freq as f64;
    let c = face * coupon_rate / f;
    let y = ytm / f;
    let base = 1.0 + y;
    let mut price = 0.0;
    let mut dprice_dy = 0.0;

    for t in 1..=periods {
        let cf = if t == periods { c + face } else { c };
        let df = base.powi(-(t));
        price += cf * df;
        dprice_dy += -(t as f64) * cf * df / base;
    }
    // dP/d(ytm) = dP/dy * (1/f)
    (price, dprice_dy / f)
}

pub fn bond_pricing(
    face_value: Fixed,
    coupon_rate: Fixed,
    ytm: Fixed,
    periods: i32,
    freq: i32,
) -> FsResult<BondPricingOutput> {
    if face_value <= Fixed::ZERO {
        return Err(FsError::new("face_value must be strictly positive"));
    }
    if coupon_rate.is_negative() {
        return Err(FsError::new("coupon_rate must be non-negative"));
    }
    if periods < 1 || periods > 1200 {
        return Err(FsError::new("periods must be between 1 and 1200"));
    }
    validate_freq(freq)?;

    let f = freq as f64;
    let face = face_value.to_f64();
    let cr = coupon_rate.to_f64();
    let y_ann = ytm.to_f64();
    let y = y_ann / f;
    if 1.0 + y <= 0.0 {
        return Err(FsError::new("1 + ytm/freq must be strictly positive"));
    }

    let c = face * cr / f;
    let base = 1.0 + y;
    let mut price = 0.0;
    let mut weighted_t = 0.0;
    let mut conv_sum = 0.0;

    for t in 1..=periods {
        let cf = if t == periods { c + face } else { c };
        let pv = cf / base.powi(t);
        let tf = t as f64;
        price += pv;
        weighted_t += (tf / f) * pv;
        conv_sum += tf * (tf + 1.0) * pv;
    }

    if price <= 0.0 || !price.is_finite() {
        return Err(FsError::new("computed bond price is invalid"));
    }

    let price_pct = (price / face) * 100.0;
    let current_yield = (face * cr) / price;
    let mac_dur = weighted_t / price;
    let mod_dur = mac_dur / base;
    let convexity = conv_sum / (price * base * base * f * f);
    let dv01 = mod_dur * price * 0.0001;

    Ok(BondPricingOutput {
        face_value,
        coupon_rate,
        ytm,
        periods,
        freq,
        clean_price: Fixed::from_f64_checked(price)?,
        price_pct_of_par: Fixed::from_f64_checked(price_pct)?,
        current_yield: Fixed::from_f64_checked(current_yield)?,
        macaulay_duration_years: Fixed::from_f64_checked(mac_dur)?,
        modified_duration_years: Fixed::from_f64_checked(mod_dur)?,
        convexity_years2: Fixed::from_f64_checked(convexity)?,
        dv01: Fixed::from_f64_checked(dv01)?,
    })
}

pub fn bond_ytm(
    face_value: Fixed,
    coupon_rate: Fixed,
    market_price: Fixed,
    periods: i32,
    freq: i32,
) -> FsResult<BondYtmOutput> {
    if face_value <= Fixed::ZERO || market_price <= Fixed::ZERO {
        return Err(FsError::new("face_value and market_price must be strictly positive"));
    }
    if coupon_rate.is_negative() {
        return Err(FsError::new("coupon_rate must be non-negative"));
    }
    if periods < 1 || periods > 1200 {
        return Err(FsError::new("periods must be between 1 and 1200"));
    }
    validate_freq(freq)?;

    let face = face_value.to_f64();
    let cr = coupon_rate.to_f64();
    let target = market_price.to_f64();
    let f = freq as f64;

    let mut lo = -0.95 * f;
    let mut hi = 5.0 * f;
    let (p_lo, _) = eval_bond_price_and_deriv(face, cr, lo, periods, freq);
    let (p_hi, _) = eval_bond_price_and_deriv(face, cr, hi, periods, freq);
    if target > p_lo || target < p_hi {
        return Err(FsError::new(
            "market_price is outside solvable YTM bracket [-95%*freq, 500%*freq]",
        ));
    }

    // Initial guess: approximate YTM
    let years = (periods as f64) / f;
    let approx = ((face * cr) + (face - target) / years) / ((face + target) * 0.5);
    let mut y = approx.clamp(lo + 1e-4, hi - 1e-4);

    let tol = 1e-11 * face;
    let mut iterations = 0usize;
    let mut converged = false;
    let mut residual = 0.0;

    for iter in 1..=100 {
        iterations = iter;
        let (p, dp) = eval_bond_price_and_deriv(face, cr, y, periods, freq);
        let diff = p - target;
        residual = diff;

        if diff > 0.0 {
            lo = y;
        } else {
            hi = y;
        }

        if diff.abs() <= tol || (hi - lo) <= 1e-12 {
            converged = true;
            break;
        }

        let next = if dp.abs() > 1e-15 {
            let cand = y - diff / dp;
            if cand > lo && cand < hi {
                cand
            } else {
                0.5 * (lo + hi)
            }
        } else {
            0.5 * (lo + hi)
        };
        y = next;
    }

    let ytm_fixed = Fixed::from_f64_checked(y)?;
    let ytm_pct = ytm_fixed.checked_mul(Fixed::HUNDRED)?;
    let res_fixed = Fixed::from_f64_checked(residual)?;

    Ok(BondYtmOutput {
        face_value,
        coupon_rate,
        market_price,
        periods,
        freq,
        ytm: ytm_fixed,
        ytm_pct,
        iterations,
        pricing_residual: res_fixed,
        converged,
    })
}

pub fn revolver_cost(
    credit_limit: Fixed,
    draws: &[RevolverDrawInput],
    base_rate: Fixed,
    spread: Fixed,
    commitment_fee_rate: Fixed,
    day_count: i32,
) -> FsResult<RevolverCostOutput> {
    if credit_limit <= Fixed::ZERO {
        return Err(FsError::new("credit_limit must be strictly positive"));
    }
    if draws.is_empty() {
        return Err(FsError::new("draws must not be empty"));
    }
    if base_rate.is_negative() || spread.is_negative() || commitment_fee_rate.is_negative() {
        return Err(FsError::new(
            "base_rate, spread, and commitment_fee_rate must be non-negative",
        ));
    }
    if day_count != 360 && day_count != 365 {
        return Err(FsError::new(format!(
            "unsupported day_count {} (expected 360 or 365)",
            day_count
        )));
    }

    let interest_rate = base_rate.checked_add(spread)?;
    let dc = Fixed::from_int(day_count as i64);

    let mut total_days: i64 = 0;
    let mut weighted_drawn_days = Fixed::ZERO;
    let mut total_interest = Fixed::ZERO;
    let mut total_commitment_fee = Fixed::ZERO;
    let mut segments = Vec::with_capacity(draws.len());

    for (idx, seg) in draws.iter().enumerate() {
        if seg.days <= 0 {
            return Err(FsError::new(format!("segment {} days must be positive", idx + 1)));
        }
        if seg.drawn.is_negative() || seg.drawn > credit_limit {
            return Err(FsError::new(format!(
                "segment {} drawn amount must be between 0 and credit_limit",
                idx + 1
            )));
        }
        let d_fixed = Fixed::from_int(seg.days);
        let undrawn = credit_limit.checked_sub(seg.drawn)?;
        let intr = seg
            .drawn
            .checked_mul(interest_rate)?
            .checked_mul(d_fixed)?
            .checked_div(dc)?;
        let fee = undrawn
            .checked_mul(commitment_fee_rate)?
            .checked_mul(d_fixed)?
            .checked_div(dc)?;
        let seg_cost = intr.checked_add(fee)?;

        total_days = total_days
            .checked_add(seg.days)
            .ok_or_else(|| FsError::new("total_days overflow"))?;
        weighted_drawn_days = weighted_drawn_days.checked_add(seg.drawn.checked_mul(d_fixed)?)?;
        total_interest = total_interest.checked_add(intr)?;
        total_commitment_fee = total_commitment_fee.checked_add(fee)?;

        segments.push(RevolverSegmentRow {
            segment: idx + 1,
            days: seg.days,
            drawn: seg.drawn,
            undrawn,
            interest: intr,
            commitment_fee: fee,
            segment_cost: seg_cost,
        });
    }

    let total_days_fixed = Fixed::from_int(total_days);
    let weighted_avg_drawn = weighted_drawn_days.checked_div(total_days_fixed)?;
    let utilization_pct = weighted_avg_drawn
        .checked_mul(Fixed::HUNDRED)?
        .checked_div(credit_limit)?;
    let total_cost = total_interest.checked_add(total_commitment_fee)?;

    let all_in_annualized_rate = if weighted_avg_drawn > Fixed::ZERO {
        total_cost
            .checked_div(weighted_avg_drawn)?
            .checked_mul(dc)?
            .checked_div(total_days_fixed)?
    } else {
        Fixed::ZERO
    };

    Ok(RevolverCostOutput {
        credit_limit,
        day_count,
        total_days,
        weighted_avg_drawn,
        utilization_pct,
        total_interest,
        total_commitment_fee,
        total_cost,
        all_in_annualized_rate,
        segments,
    })
}
