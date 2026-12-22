use crate::error::{FsError, FsResult};
use crate::fixed::Fixed;
use crate::model::{
    FxCurrencyExposureRow, FxExposureMatrixOutput, FxForwardPvOutput, FxPositionInput,
    FxShockScenarioInput, FxStressScenarioRow, FxStressVarOutput, HedgeEffectivenessOutput,
};
use std::collections::BTreeMap;

pub fn fx_exposure_matrix(
    positions: &[FxPositionInput],
    spot_rates: &BTreeMap<String, Fixed>,
    base_currency: &str,
) -> FsResult<FxExposureMatrixOutput> {
    if positions.is_empty() {
        return Err(FsError::new("positions must not be empty"));
    }
    let base = base_currency.trim().to_uppercase();
    if base.is_empty() {
        return Err(FsError::new("base_currency must not be empty"));
    }

    let mut rates_upper: BTreeMap<String, Fixed> = BTreeMap::new();
    for (k, &v) in spot_rates {
        if v <= Fixed::ZERO {
            return Err(FsError::new(format!("spot rate for '{}' must be positive", k)));
        }
        rates_upper.insert(k.trim().to_uppercase(), v);
    }
    rates_upper.entry(base.clone()).or_insert(Fixed::ONE);

    // (long, short, hedge)
    let mut agg: BTreeMap<String, (Fixed, Fixed, Fixed)> = BTreeMap::new();

    for p in positions {
        let ccy = p.currency.trim().to_uppercase();
        if ccy.is_empty() {
            return Err(FsError::new("currency code must not be empty"));
        }
        if !rates_upper.contains_key(&ccy) {
            return Err(FsError::new(format!("missing spot rate for currency '{}'", ccy)));
        }
        let entry = agg
            .entry(ccy)
            .or_insert((Fixed::ZERO, Fixed::ZERO, Fixed::ZERO));
        match p.kind.trim().to_ascii_lowercase().as_str() {
            "long" | "asset" | "receivable" => {
                if p.amount.is_negative() {
                    return Err(FsError::new("long position amount must be non-negative"));
                }
                entry.0 = entry.0.checked_add(p.amount)?;
            }
            "short" | "liability" | "payable" => {
                if p.amount.is_negative() {
                    return Err(FsError::new("short position amount must be non-negative"));
                }
                entry.1 = entry.1.checked_add(p.amount)?;
            }
            "hedge" => {
                entry.2 = entry.2.checked_add(p.amount)?;
            }
            other => {
                return Err(FsError::new(format!(
                    "unsupported position kind '{}' (expected long, short, or hedge)",
                    other
                )));
            }
        }
    }

    let mut rows = Vec::with_capacity(agg.len());
    let mut total_net_base = Fixed::ZERO;
    let mut total_hedge_base = Fixed::ZERO;
    let mut total_unhedged_base = Fixed::ZERO;
    let mut total_gross_unhedged_base = Fixed::ZERO;
    let mut total_gross_net_base = Fixed::ZERO;
    let mut total_abs_hedge_base = Fixed::ZERO;

    for (ccy, (long_o, short_o, hedge_o)) in &agg {
        let rate = rates_upper[ccy];
        let net_o = long_o.checked_sub(*short_o)?;
        let unhedged_o = net_o.checked_sub(*hedge_o)?;
        let net_b = net_o.checked_mul(rate)?;
        let hedge_b = hedge_o.checked_mul(rate)?;
        let unhedged_b = unhedged_o.checked_mul(rate)?;

        let hedge_ratio_pct = if !net_o.is_zero() {
            hedge_o
                .abs()
                .checked_mul(Fixed::HUNDRED)?
                .checked_div(net_o.abs())?
        } else {
            Fixed::ZERO
        };

        total_net_base = total_net_base.checked_add(net_b)?;
        total_hedge_base = total_hedge_base.checked_add(hedge_b)?;
        total_unhedged_base = total_unhedged_base.checked_add(unhedged_b)?;
        total_gross_unhedged_base = total_gross_unhedged_base.checked_add(unhedged_b.abs())?;
        total_gross_net_base = total_gross_net_base.checked_add(net_b.abs())?;
        total_abs_hedge_base = total_abs_hedge_base.checked_add(hedge_b.abs())?;

        rows.push(FxCurrencyExposureRow {
            currency: ccy.clone(),
            spot_rate: rate,
            long_orig: *long_o,
            short_orig: *short_o,
            net_orig: net_o,
            hedge_orig: *hedge_o,
            unhedged_orig: unhedged_o,
            net_base: net_b,
            hedge_base: hedge_b,
            unhedged_base: unhedged_b,
            hedge_ratio_pct,
            concentration_pct: Fixed::ZERO,
        });
    }

    if total_gross_unhedged_base > Fixed::ZERO {
        for r in &mut rows {
            r.concentration_pct = r
                .unhedged_base
                .abs()
                .checked_mul(Fixed::HUNDRED)?
                .checked_div(total_gross_unhedged_base)?;
        }
    }

    let overall_hedge_ratio_pct = if total_gross_net_base > Fixed::ZERO {
        total_abs_hedge_base
            .checked_mul(Fixed::HUNDRED)?
            .checked_div(total_gross_net_base)?
    } else {
        Fixed::ZERO
    };

    Ok(FxExposureMatrixOutput {
        base_currency: base,
        total_net_base,
        total_hedge_base,
        total_unhedged_base,
        total_gross_unhedged_base,
        overall_hedge_ratio_pct,
        currencies: rows,
    })
}

pub fn fx_forward_pv(
    notional: Fixed,
    spot_rate: Fixed,
    forward_rate: Fixed,
    domestic_rate: Fixed,
    foreign_rate: Fixed,
    tenor_days: Fixed,
    direction: &str,
) -> FsResult<FxForwardPvOutput> {
    if notional <= Fixed::ZERO || spot_rate <= Fixed::ZERO || forward_rate <= Fixed::ZERO {
        return Err(FsError::new(
            "notional, spot_rate, and forward_rate must be strictly positive",
        ));
    }
    if tenor_days.is_negative() {
        return Err(FsError::new("tenor_days must be non-negative"));
    }

    let dir_norm = direction.trim().to_ascii_lowercase();
    let dir_sign: f64 = match dir_norm.as_str() {
        "buy_foreign" | "long" => 1.0,
        "sell_foreign" | "short" => -1.0,
        _ => {
            return Err(FsError::new(format!(
                "invalid direction '{}' (expected buy_foreign, sell_foreign, long, or short)",
                direction
            )));
        }
    };

    let t = tenor_days.to_f64() / 365.0;
    let r_dom = domestic_rate.to_f64();
    let r_for = foreign_rate.to_f64();
    let denom_for = 1.0 + r_for * t;
    let denom_dom = 1.0 + r_dom * t;
    if denom_for <= 0.0 || denom_dom <= 0.0 {
        return Err(FsError::new("invalid interest rate causing non-positive discount denominator"));
    }

    let spot_f = spot_rate.to_f64();
    let fwd_f = forward_rate.to_f64();
    let theo_fwd_f = spot_f * denom_dom / denom_for;
    let df_dom_f = 1.0 / denom_dom;
    let mtm_pv_f = dir_sign * notional.to_f64() * (theo_fwd_f - fwd_f) * df_dom_f;

    let theoretical_forward_rate = Fixed::from_f64_checked(theo_fwd_f)?;
    let swap_points = theoretical_forward_rate.checked_sub(spot_rate)?;
    let discount_factor_domestic = Fixed::from_f64_checked(df_dom_f)?;
    let mtm_pv_domestic = Fixed::from_f64_checked(mtm_pv_f)?;

    Ok(FxForwardPvOutput {
        direction: dir_norm,
        notional,
        spot_rate,
        contract_forward_rate: forward_rate,
        theoretical_forward_rate,
        swap_points,
        discount_factor_domestic,
        mtm_pv_domestic,
    })
}

pub fn hedge_effectiveness(
    hedged_changes: &[Fixed],
    hedging_changes: &[Fixed],
) -> FsResult<HedgeEffectivenessOutput> {
    if hedged_changes.is_empty() || hedging_changes.is_empty() {
        return Err(FsError::new("hedged_changes and hedging_changes must not be empty"));
    }
    if hedged_changes.len() != hedging_changes.len() {
        return Err(FsError::new(
            "hedged_changes and hedging_changes must have identical length",
        ));
    }

    let mut cum_hedged = Fixed::ZERO;
    let mut cum_hedging = Fixed::ZERO;
    let mut period_ratios = Vec::with_capacity(hedged_changes.len());

    for (&h, &g) in hedged_changes.iter().zip(hedging_changes.iter()) {
        cum_hedged = cum_hedged.checked_add(h)?;
        cum_hedging = cum_hedging.checked_add(g)?;
        if h.is_zero() {
            period_ratios.push(None);
        } else {
            period_ratios.push(Some((-g).checked_div(h)?));
        }
    }

    if cum_hedged.is_zero() {
        return Err(FsError::new(
            "cumulative hedged item change is zero; dollar-offset ratio is undefined",
        ));
    }

    let cum_ratio = (-cum_hedging).checked_div(cum_hedged)?;
    let cum_pct = cum_ratio.checked_mul(Fixed::HUNDRED)?;
    let lower_bound = Fixed::parse_str("0.80")?;
    let upper_bound = Fixed::parse_str("1.25")?;
    let is_effective = cum_ratio >= lower_bound && cum_ratio <= upper_bound;

    // IFRS 9 lower-of-absolute-values rule for cash flow hedge OCI vs P&L ineffectiveness
    let opposite_signs = (cum_hedged.raw() > 0 && cum_hedging.raw() < 0)
        || (cum_hedged.raw() < 0 && cum_hedging.raw() > 0);
    let effective_oci = if opposite_signs {
        let min_abs = cum_hedged.abs().min(cum_hedging.abs());
        if cum_hedging.is_negative() {
            -min_abs
        } else {
            min_abs
        }
    } else {
        Fixed::ZERO
    };
    let ineffective_pnl = cum_hedging.checked_sub(effective_oci)?;
    let residual = effective_oci
        .checked_add(ineffective_pnl)?
        .checked_sub(cum_hedging)?;

    // OLS regression: y = -hedging_changes, x = hedged_changes
    let (regression_slope, r_squared) = if hedged_changes.len() >= 2 {
        let n = hedged_changes.len() as f64;
        let xs: Vec<f64> = hedged_changes.iter().map(|v| v.to_f64()).collect();
        let ys: Vec<f64> = hedging_changes.iter().map(|v| -v.to_f64()).collect();
        let mean_x = xs.iter().sum::<f64>() / n;
        let mean_y = ys.iter().sum::<f64>() / n;
        let mut sxx = 0.0;
        let mut syy = 0.0;
        let mut sxy = 0.0;
        for i in 0..xs.len() {
            let dx = xs[i] - mean_x;
            let dy = ys[i] - mean_y;
            sxx += dx * dx;
            syy += dy * dy;
            sxy += dx * dy;
        }
        if sxx > 1e-18 {
            let slope = sxy / sxx;
            let r2 = if syy > 1e-18 {
                (sxy * sxy) / (sxx * syy)
            } else {
                1.0
            };
            (
                Some(Fixed::from_f64_checked(slope)?),
                Some(Fixed::from_f64_checked(r2.clamp(0.0, 1.0))?),
            )
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    Ok(HedgeEffectivenessOutput {
        periods_count: hedged_changes.len(),
        cumulative_hedged_change: cum_hedged,
        cumulative_hedging_change: cum_hedging,
        cumulative_offset_ratio: cum_ratio,
        cumulative_offset_pct: cum_pct,
        is_effective_80_125: is_effective,
        effective_portion_oci: effective_oci,
        ineffective_portion_pnl: ineffective_pnl,
        conserved: residual.is_zero(),
        conservation_residual: residual,
        regression_slope,
        r_squared,
        period_ratios,
    })
}

pub fn fx_stress_var(
    exposures: &BTreeMap<String, Fixed>,
    scenarios: &[FxShockScenarioInput],
) -> FsResult<FxStressVarOutput> {
    if exposures.is_empty() {
        return Err(FsError::new("exposures must not be empty"));
    }
    if scenarios.is_empty() {
        return Err(FsError::new("shocks scenarios must not be empty"));
    }

    let exp_upper: BTreeMap<String, Fixed> = exposures
        .iter()
        .map(|(k, &v)| (k.trim().to_uppercase(), v))
        .collect();

    let mut rows = Vec::with_capacity(scenarios.len());
    let mut worst_name = String::new();
    let mut worst_pnl = Fixed(i128::MAX);
    let mut best_name = String::new();
    let mut best_pnl = Fixed(i128::MIN);
    let mut sum_pnl = Fixed::ZERO;

    for sc in scenarios {
        if sc.name.trim().is_empty() {
            return Err(FsError::new("scenario name must not be empty"));
        }
        let mut by_ccy = BTreeMap::new();
        let mut total = Fixed::ZERO;
        for (ccy, &exp_amt) in &exp_upper {
            let shock = sc
                .shocks
                .get(ccy)
                .or_else(|| sc.shocks.get(&ccy.to_lowercase()))
                .copied()
                .unwrap_or(Fixed::ZERO);
            let pnl = exp_amt.checked_mul(shock)?;
            by_ccy.insert(ccy.clone(), pnl);
            total = total.checked_add(pnl)?;
        }
        if total < worst_pnl {
            worst_pnl = total;
            worst_name = sc.name.clone();
        }
        if total > best_pnl {
            best_pnl = total;
            best_name = sc.name.clone();
        }
        sum_pnl = sum_pnl.checked_add(total)?;
        rows.push(FxStressScenarioRow {
            name: sc.name.clone(),
            total_pnl_base: total,
            by_currency_pnl: by_ccy,
        });
    }

    let avg = sum_pnl.checked_div(Fixed::from_int(scenarios.len() as i64))?;

    Ok(FxStressVarOutput {
        scenarios_count: scenarios.len(),
        worst_scenario: worst_name,
        worst_pnl_base: worst_pnl,
        best_scenario: best_name,
        best_pnl_base: best_pnl,
        average_pnl_base: avg,
        scenarios: rows,
    })
}
